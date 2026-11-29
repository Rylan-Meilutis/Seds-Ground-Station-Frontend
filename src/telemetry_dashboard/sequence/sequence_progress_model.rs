//! Versioned observation DTO and UI-only sequence state. No command transport lives here.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const VERSION: u16 = 1;
pub const MAX_ACTIVE: usize = 4;
pub const MAX_TERMINAL: usize = 32;
pub const MAX_RESULT_LINKS: usize = 200;
pub const MAX_STEPS: usize = 160;
pub const MAX_WATCH: usize = 8;
pub const MAX_ACTIVE_BYTES: usize = 32 * 1024;
pub const MAX_RESULT_BYTES: usize = 128 * 1024;
pub const MAX_MEMORY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunKey {
    pub backend_instance: String,
    pub reset_epoch: String,
    pub run_id: String,
}
impl RunKey {
    pub fn valid(&self) -> bool {
        fn hex(s: &str, n: usize) -> bool {
            s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit())
        }
        hex(&self.backend_instance, 32) && hex(&self.reset_epoch, 16) && hex(&self.run_id, 32)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    ValveSelfTest,
    NitrogenTest,
    Fill,
    Turbocharge,
    ColdFlow,
    ContinueFillSequence,
    IgniterSequence,
}
impl Kind {
    pub fn has_gse_safe_cancel(self) -> bool {
        matches!(
            self,
            Self::ValveSelfTest
                | Self::NitrogenTest
                | Self::Fill
                | Self::Turbocharge
                | Self::ColdFlow
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Running,
    Paused,
    Cancelling,
    Passed,
    Failed,
    Cancelled,
    Interrupted,
    Unknown,
}
impl Outcome {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Passed | Self::Failed | Self::Cancelled | Self::Interrupted
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Planned,
    Current,
    Watching,
    Passed,
    Failed,
    Skipped,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Planned,
    Commanded,
    ElectricalConfirmed,
    BoardReported,
    Measured,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Boolean(bool),
    Number(f64),
}
impl Value {
    fn finite(&self) -> bool {
        !matches!(self, Self::Number(v) if !v.is_finite())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub id: String,
    pub label: String,
    pub target: Option<Value>,
    pub observed: Option<Value>,
    pub unit: Option<String>,
    pub age_ms: Option<u64>,
    pub valid_for_ms: u64,
    pub evidence: Evidence,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub label: String,
    pub state: StepState,
    #[serde(default)]
    pub watch: Vec<Watch>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u16,
    pub key: RunKey,
    pub revision: u64,
    pub kind: Kind,
    pub outcome: Outcome,
    pub origin_client: Option<String>,
    pub title: String,
    pub message: String,
    pub current_step: Option<String>,
    pub next_step: Option<String>,
    pub steps: Vec<Step>,
    pub observed_age_ms: u64,
    pub valid_for_ms: u64,
    #[serde(default)]
    pub cancel_allowed: bool,
    #[serde(default)]
    pub cold_flow_release_allowed: bool,
    #[serde(default)]
    pub notification_id: Option<u64>,
    #[serde(default)]
    pub notification_timestamp_ms: Option<i64>,
    #[serde(default)]
    pub reporting_error: Option<String>,
    #[serde(default)]
    pub watch_history_truncated: bool,
    #[serde(default = "complete_details")]
    pub details_complete: bool,
}
fn complete_details() -> bool {
    true
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Bounds,
    Stale,
    Conflict,
    NoCapacity,
    NotCurrent,
    Permission,
    Unavailable,
}
impl Snapshot {
    /// Compact authoritative terminal header; no synthetic step states.
    pub fn compact_result(&self) -> Self {
        Self {
            version: self.version,
            key: self.key.clone(),
            revision: self.revision,
            kind: self.kind,
            outcome: self.outcome,
            origin_client: self.origin_client.clone(),
            title: self.title.clone(),
            message: self.message.clone(),
            current_step: None,
            next_step: None,
            steps: Vec::new(),
            observed_age_ms: self.observed_age_ms,
            valid_for_ms: self.valid_for_ms,
            cancel_allowed: false,
            cold_flow_release_allowed: false,
            notification_id: self.notification_id,
            notification_timestamp_ms: self.notification_timestamp_ms,
            reporting_error: self.reporting_error.clone(),
            watch_history_truncated: self.watch_history_truncated,
            details_complete: false,
        }
    }
    fn memory_bytes(&self) -> usize {
        let mut bytes = std::mem::size_of::<Self>()
            + self.key.backend_instance.capacity()
            + self.key.reset_epoch.capacity()
            + self.key.run_id.capacity()
            + self.title.capacity()
            + self.message.capacity()
            + self.steps.capacity() * std::mem::size_of::<Step>();
        for value in [
            &self.origin_client,
            &self.current_step,
            &self.next_step,
            &self.reporting_error,
        ]
        .into_iter()
        .flatten()
        {
            bytes += value.capacity();
        }
        for step in &self.steps {
            bytes += step.id.capacity()
                + step.label.capacity()
                + step.watch.capacity() * std::mem::size_of::<Watch>();
            for watch in &step.watch {
                bytes += watch.id.capacity()
                    + watch.label.capacity()
                    + watch.unit.as_ref().map_or(0, String::capacity);
            }
        }
        bytes
    }
    pub fn validate(&self) -> Result<(), Error> {
        if !self.details_complete
            && (!self.outcome.terminal()
                || !self.steps.is_empty()
                || self.current_step.is_some()
                || self.next_step.is_some()
                || self.cancel_allowed)
        {
            return Err(Error::Invalid);
        }

        let label = |s: &str| !s.is_empty() && s.len() <= 96;
        if self.version != VERSION
            || !self.key.valid()
            || self.revision == 0
            || !label(&self.title)
            || self.message.len() > 512
            || self.steps.len() > MAX_STEPS
            || self.valid_for_ms == 0
            || self.valid_for_ms > 2000
            || self.origin_client.as_ref().is_some_and(|s| s.len() > 128)
            || self.reporting_error.as_ref().is_some_and(|s| s.len() > 512)
        {
            return Err(Error::Invalid);
        }
        let mut ids = std::collections::HashSet::new();
        for step in &self.steps {
            if !label(&step.id)
                || !label(&step.label)
                || !ids.insert(&step.id)
                || step.watch.len() > MAX_WATCH
            {
                return Err(Error::Invalid);
            }
            for watch in &step.watch {
                if !label(&watch.id)
                    || !label(&watch.label)
                    || watch.valid_for_ms > 2000
                    || watch.unit.as_ref().is_some_and(|s| s.len() > 24)
                    || watch.target.as_ref().is_some_and(|v| !v.finite())
                    || watch.observed.as_ref().is_some_and(|v| !v.finite())
                {
                    return Err(Error::Invalid);
                }
                if watch.observed.is_some()
                    && (watch.evidence == Evidence::Unknown
                        || watch.valid_for_ms == 0
                        || watch.age_ms.is_none_or(|age| age > watch.valid_for_ms))
                {
                    return Err(Error::Invalid);
                }
                if matches!(
                    watch.evidence,
                    Evidence::Measured | Evidence::ElectricalConfirmed | Evidence::BoardReported
                ) && (watch.observed.is_none()
                    || watch.valid_for_ms == 0
                    || watch.age_ms.is_none_or(|age| age > watch.valid_for_ms))
                {
                    return Err(Error::Invalid);
                }
            }
        }
        for id in [&self.current_step, &self.next_step].into_iter().flatten() {
            if !ids.contains(id) {
                return Err(Error::Invalid);
            }
        }
        if self.cold_flow_release_allowed
            && (self.kind != Kind::ColdFlow || self.outcome != Outcome::Running)
        {
            return Err(Error::Invalid);
        }
        if self.outcome.terminal() && self.cancel_allowed {
            return Err(Error::Invalid);
        }
        if self.cancel_allowed && !self.kind.has_gse_safe_cancel() {
            return Err(Error::Invalid);
        }
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Invalid)?.len();
        let limit = if self.outcome.terminal() {
            MAX_RESULT_BYTES
        } else {
            MAX_ACTIVE_BYTES
        };
        if bytes > limit || self.memory_bytes() > MAX_MEMORY_BYTES {
            return Err(Error::Bounds);
        }
        Ok(())
    }
}

/// Live server admission for one run control; `reason` explains a refusal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    #[serde(default)]
    pub allowed: bool,
    #[serde(default)]
    pub reason: Option<String>,
}
/// Station-provided Pause/Resume/Cancel admission for the current run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunControls {
    pub key: RunKey,
    #[serde(default)]
    pub pause: Gate,
    #[serde(default)]
    pub resume: Gate,
    #[serde(default)]
    pub cancel: Gate,
    /// The nitrogen test holds pressure and offers Cold flow or Dump.
    #[serde(default)]
    pub hold_choice: Option<HoldChoice>,
}
/// Station-provided choice at a nitrogen-test pressure hold, with reasons.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldChoice {
    pub message: String,
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub cold_flow: Gate,
    #[serde(default)]
    pub dump: Gate,
}
impl RunControls {
    fn valid(&self) -> bool {
        let choice = self.hold_choice.as_ref();
        self.key.valid()
            && choice.is_none_or(|c| c.message.len() <= 512)
            && [&self.pause, &self.resume, &self.cancel]
                .into_iter()
                .chain(choice.map(|c| &c.cold_flow))
                .chain(choice.map(|c| &c.dump))
                .all(|gate| gate.reason.as_ref().is_none_or(|r| r.len() <= 512))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
}
// Only limits unsolicited surfacing of old results; open views never expire.
const RECENT_RESULT_WINDOW_MS: u64 = 4000;
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub snapshot: Snapshot,
    pub observed_at_ms: u64,
    pub minimized: bool,
    pub visible: bool,
    pub cancel_pending: bool,
    /// A Pause or Resume request awaiting the station's next revision.
    pub control_pending: Option<Control>,
    pub historical: bool,
    pub applied_retired: bool,
    pub loading_steps: Vec<(String, String)>,
    manual_minimize: bool,
}
impl Panel {
    pub fn age_ms(&self, now: u64) -> Option<u64> {
        now.checked_sub(self.observed_at_ms)
            .map(|age| age.saturating_add(self.snapshot.observed_age_ms))
    }
    pub fn fresh(&self, now: u64) -> bool {
        !self.applied_retired
            && self.snapshot.reporting_error.is_none()
            && self
                .age_ms(now)
                .is_some_and(|age| age <= self.snapshot.valid_for_ms)
    }
    pub fn observed_value<'a>(&self, watch: &'a Watch, now: u64) -> Option<&'a Value> {
        let age = self.age_ms(now)?;
        if !self.fresh(now) || watch.evidence == Evidence::Unknown {
            return None;
        }
        if watch
            .age_ms
            .is_none_or(|own| own.saturating_add(age) > watch.valid_for_ms)
        {
            return None;
        }
        watch.observed.as_ref()
    }
    pub fn can_release(&self, now: u64, permission: bool) -> bool {
        permission
            && self.fresh(now)
            && !self.cancel_pending
            && !self.historical
            && self.snapshot.kind == Kind::ColdFlow
            && self.snapshot.outcome == Outcome::Running
            && self.snapshot.cold_flow_release_allowed
    }
    pub fn can_cancel(&self, now: u64, permission: bool, api_version: Option<u16>) -> bool {
        permission
            && api_version == Some(VERSION)
            && self.fresh(now)
            && !self.cancel_pending
            && !self.historical
            && self.snapshot.cancel_allowed
            && self.snapshot.kind.has_gse_safe_cancel()
            && matches!(self.snapshot.outcome, Outcome::Running | Outcome::Paused)
    }
    /// Pause while running, Resume while paused; both need live station admission.
    pub fn can_control(
        &self,
        control: Control,
        now: u64,
        permission: bool,
        gates: Option<&RunControls>,
    ) -> bool {
        let (outcome, gate) = match control {
            Control::Pause => (Outcome::Running, gates.map(|g| &g.pause)),
            Control::Resume => (Outcome::Paused, gates.map(|g| &g.resume)),
        };
        permission
            && self.fresh(now)
            && !self.cancel_pending
            && self.control_pending.is_none()
            && !self.historical
            && self.snapshot.outcome == outcome
            && gate.is_some_and(|gate| gate.allowed)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct BoardDisplay {
    pub connected: bool,
    pub known: bool,
    pub boot: Option<String>,
    pub epoch: Option<u32>,
    pub outputs: Option<u32>,
    #[serde(default)]
    pub outputs_age_ms: Option<u64>,
}
pub type BoardDisplayMap = std::collections::BTreeMap<String, BoardDisplay>;
impl BoardDisplay {
    fn valid(&self) -> bool {
        self.boot
            .as_ref()
            .is_none_or(|boot| boot.len() == 16 && boot.bytes().all(|b| b.is_ascii_hexdigit()))
            && (!self.known
                || (self.connected
                    && self.boot.as_ref().is_some_and(|boot| {
                        boot.len() == 16
                            && boot.bytes().all(|b| b.is_ascii_hexdigit())
                            && boot != "0000000000000000"
                            && boot != "ffffffffffffffff"
                    })
                    && self.epoch.is_some_and(|epoch| epoch > 0)
                    && self.outputs.is_some()
                    && self.outputs_age_ms.is_some_and(|age| age != u64::MAX)))
    }
}
pub type OutputDisplayMap = std::collections::BTreeMap<usize, bool>;
#[derive(Clone)]
struct OutputReceipt {
    boot: String,
    epoch: u32,
    value: bool,
    received_at: u64,
    source_age_ms: u64,
}
#[derive(Default)]
struct OutputCache {
    receipts: std::collections::BTreeMap<usize, OutputReceipt>,
    generations: std::collections::BTreeMap<String, (String, u32)>,
    fences: std::collections::BTreeMap<String, u64>,
    query_fences: std::collections::BTreeMap<String, u64>,
    last_received: Option<u64>,
}
fn output_source(index: usize) -> Option<(&'static str, u32)> {
    Some(match index {
        0 => ("VB", 1),
        1 => ("VB", 2),
        2 => ("VB", 4),
        3 => ("AB", 2),
        4 => ("AB", 4),
        _ => return None,
    })
}
fn output_index(watch: &Watch) -> Option<usize> {
    let index = watch
        .id
        .strip_prefix("board-output-")
        .or_else(|| watch.id.strip_prefix("cold-valve-"))?
        .parse()
        .ok()?;
    output_source(index)?;
    Some(index)
}
pub fn board_output_metadata_present(watch: &Watch, boards: &BoardDisplayMap) -> bool {
    output_index(watch)
        .and_then(output_source)
        .is_some_and(|(board, _)| boards.contains_key(board))
}
pub fn board_output_display(watch: &Watch, outputs: &OutputDisplayMap) -> Option<Value> {
    outputs
        .get(&output_index(watch)?)
        .copied()
        .map(Value::Boolean)
}
impl OutputCache {
    fn accepts_clock(&self, received: u64) -> bool {
        self.last_received.is_none_or(|old| received >= old)
    }
    fn clear_board(&mut self, board: &str) {
        self.receipts
            .retain(|index, _| output_source(*index).is_some_and(|(source, _)| source != board));
    }
    fn offer(&mut self, index: usize, row: &BoardDisplay, value: bool, age: u64, received: u64) {
        if age == u64::MAX {
            return;
        }
        let Some(boot) = row.boot.as_ref() else {
            return;
        };
        let Some(epoch) = row.epoch else {
            return;
        };
        if let Some(old) = self.receipts.get(&index) {
            let old_age = received
                .checked_sub(old.received_at)
                .and_then(|elapsed| old.source_age_ms.checked_add(elapsed));
            if old.boot == *boot
                && old.epoch == epoch
                && old_age.is_some_and(|old_age| age >= old_age)
            {
                return;
            }
        }
        self.receipts.insert(
            index,
            OutputReceipt {
                boot: boot.clone(),
                epoch,
                value,
                received_at: received,
                source_age_ms: age,
            },
        );
    }
    /// Fixed capacity: two generations and five Boolean output receipts. Neither
    /// duplicate polls nor producer expiry can renew an original source stamp.
    fn observe(&mut self, boards: &BoardDisplayMap, panels: &[Panel], received: u64) -> bool {
        if !self.accepts_clock(received) {
            self.receipts.clear();
            return false;
        }
        for board in ["AB", "VB"] {
            let row = boards
                .get(board)
                .filter(|row| row.valid() && row.connected && row.known);
            let Some(row) = row else {
                self.clear_board(board);
                self.generations.remove(board);
                self.fences.insert(board.into(), received);
                self.query_fences.insert(board.into(), received);
                continue;
            };
            let generation = (row.boot.clone().unwrap(), row.epoch.unwrap());
            if self
                .generations
                .get(board)
                .is_some_and(|old| old != &generation)
            {
                self.clear_board(board);
                self.fences.insert(board.into(), received);
            }
            self.generations.insert(board.into(), generation);
            for index in 0..5 {
                let (source, bit) = output_source(index).unwrap();
                if source == board
                    && self.query_fences.get(board).is_none_or(|fence| {
                        received
                            .checked_sub(*fence)
                            .is_some_and(|elapsed| row.outputs_age_ms.unwrap() < elapsed)
                    })
                {
                    self.offer(
                        index,
                        row,
                        row.outputs.unwrap() & bit != 0,
                        row.outputs_age_ms.unwrap(),
                        received,
                    );
                }
            }
        }
        for panel in panels
            .iter()
            .filter(|panel| !panel.historical && !panel.snapshot.outcome.terminal())
        {
            let current = panel
                .snapshot
                .current_step
                .as_ref()
                .and_then(|id| panel.snapshot.steps.iter().find(|step| &step.id == id));
            for watch in current.into_iter().flat_map(|step| &step.watch) {
                if watch.evidence != Evidence::BoardReported {
                    continue;
                }
                let Some(index) = output_index(watch) else {
                    continue;
                };
                let (board, _) = output_source(index).unwrap();
                let Some(row) = boards
                    .get(board)
                    .filter(|row| row.valid() && row.connected && row.known)
                else {
                    continue;
                };
                let Some(Value::Boolean(value)) = panel.observed_value(watch, received) else {
                    continue;
                };
                let Some(age) = panel
                    .age_ms(received)
                    .and_then(|age| watch.age_ms.and_then(|own| age.checked_add(own)))
                else {
                    continue;
                };
                if self.fences.get(board).is_some_and(|fence| {
                    received
                        .checked_sub(*fence)
                        .is_none_or(|elapsed| age >= elapsed)
                }) {
                    continue;
                }
                self.offer(index, row, *value, age, received);
            }
        }
        self.last_received = Some(received);
        true
    }
    fn values(&self) -> OutputDisplayMap {
        self.receipts
            .iter()
            .map(|(index, row)| (*index, row.value))
            .collect()
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Envelope {
    pub version: u16,
    pub backend_instance: String,
    pub reset_epoch: String,
    pub cancel_api_version: u16,
    pub active: Vec<Snapshot>,
    pub terminal: Vec<Snapshot>,
    pub reporting_error: Option<String>,
    #[serde(default)]
    pub result_links: Vec<ResultNotice>,
    #[serde(default)]
    pub board_display: BoardDisplayMap,
    #[serde(default)]
    pub controls: Vec<RunControls>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultNotice {
    pub key: RunKey,
    pub notification_id: u64,
    pub timestamp_ms: i64,
    pub warning: bool,
}
#[derive(Default)]
pub struct Model {
    source_epoch: u64,
    on_actions: bool,
    expected_scope: Option<(String, String)>,
    pub board_display: BoardDisplayMap,
    output_cache: OutputCache,
    panels: Vec<Panel>,
    results: VecDeque<Snapshot>,
    notices: VecDeque<ResultNotice>,
    pub unavailable: bool,
    pub result_error: Option<String>,
    requested_details: VecDeque<RunKey>,
    release_pending: Vec<RunKey>,
    controls: Vec<RunControls>,
}
impl Model {
    /// A single authenticated station observation. Validate the whole envelope
    /// before applying any part; a wrong source cannot clear the current context.
    pub fn accept_envelope(
        &mut self,
        epoch: u64,
        envelope: Envelope,
        observed_at: u64,
        now: u64,
    ) -> Result<(), Error> {
        if epoch != self.source_epoch {
            return Err(Error::Stale);
        }
        if !self.output_cache.accepts_clock(observed_at) {
            self.output_cache.receipts.clear();
            self.unavailable = true;
            return Err(Error::Stale);
        }
        let scope = RunKey {
            backend_instance: envelope.backend_instance.clone(),
            reset_epoch: envelope.reset_epoch.clone(),
            run_id: "0".repeat(32),
        };
        if envelope.version != VERSION
            || envelope.cancel_api_version != VERSION
            || !scope.valid()
            || envelope.active.len() > MAX_ACTIVE
            || envelope.terminal.len() > MAX_TERMINAL
            || envelope.result_links.len() > MAX_RESULT_LINKS
            || envelope.board_display.len() > 2
            || envelope.controls.len() > MAX_ACTIVE
            || envelope
                .controls
                .iter()
                .any(|c| !c.valid() || c.key.backend_instance != envelope.backend_instance)
            || envelope
                .board_display
                .iter()
                .any(|(id, row)| !matches!(id.as_str(), "AB" | "VB") || !row.valid())
        {
            self.unavailable = true;
            return Err(Error::Invalid);
        }
        let mut keys = Vec::with_capacity(MAX_ACTIVE + MAX_TERMINAL);
        for snapshot in envelope.active.iter().chain(&envelope.terminal) {
            snapshot.validate()?;
            if snapshot.key.backend_instance != envelope.backend_instance
                || keys.contains(&snapshot.key)
            {
                self.unavailable = true;
                return Err(Error::Conflict);
            }
            keys.push(snapshot.key.clone());
        }
        if envelope
            .active
            .iter()
            .any(|s| s.outcome.terminal() || s.key.reset_epoch != envelope.reset_epoch)
            || envelope.terminal.iter().any(|s| !s.outcome.terminal())
        {
            self.unavailable = true;
            return Err(Error::Invalid);
        }
        let mut link_ids = Vec::with_capacity(envelope.result_links.len());
        for link in &envelope.result_links {
            if !link.key.valid()
                || link.key.backend_instance != envelope.backend_instance
                || link.notification_id == 0
                || link_ids.contains(&(link.notification_id, link.timestamp_ms))
            {
                self.unavailable = true;
                return Err(Error::Invalid);
            }
            link_ids.push((link.notification_id, link.timestamp_ms));
        }
        self.set_scope(
            epoch,
            envelope.backend_instance,
            envelope.reset_epoch.clone(),
        );
        for snapshot in envelope.active {
            let key = snapshot.key.clone();
            self.accept(epoch, snapshot, observed_at, now)?;
            // Only the header-validated CURRENT envelope can re-establish an
            // active projection. Immutable result/history reads cannot.
            if let Some(panel) = self
                .panels
                .iter_mut()
                .find(|panel| panel.snapshot.key == key)
            {
                panel.applied_retired = false;
            }
        }
        for snapshot in envelope.terminal {
            if snapshot.key.reset_epoch == envelope.reset_epoch
                && (self
                    .panels
                    .iter()
                    .any(|panel| panel.snapshot.key == snapshot.key)
                    || snapshot.observed_age_ms < RECENT_RESULT_WINDOW_MS)
            {
                self.accept(epoch, snapshot, observed_at, now)?;
            } else {
                self.catalog(snapshot);
            }
        }
        for link in envelope.result_links {
            if !self.notices.iter().any(|old| {
                old.key == link.key
                    && old.notification_id == link.notification_id
                    && old.timestamp_ms == link.timestamp_ms
            }) {
                self.notices.push_back(link);
            }
        }
        while self.notices.len() > MAX_RESULT_LINKS {
            self.notices.pop_front();
        }
        if !self
            .output_cache
            .observe(&envelope.board_display, &self.panels, observed_at)
        {
            self.unavailable = true;
            return Err(Error::Stale);
        }
        self.board_display = envelope.board_display;
        self.controls = envelope.controls;
        self.unavailable = envelope.reporting_error.is_some();
        Ok(())
    }
    /// The station's latest live Pause/Resume/Cancel admission for a run.
    pub fn controls(&self, key: &RunKey) -> Option<&RunControls> {
        if self.unavailable {
            return None;
        }
        self.controls.iter().find(|c| &c.key == key)
    }
    pub fn can_control(&self, key: &RunKey, control: Control, now: u64, permission: bool) -> bool {
        let gates = self.controls(key);
        self.panels
            .iter()
            .any(|p| &p.snapshot.key == key && p.can_control(control, now, permission, gates))
    }
    pub fn request_control(
        &mut self,
        key: &RunKey,
        control: Control,
        now: u64,
        permission: bool,
    ) -> Result<RunKey, Error> {
        if self.unavailable {
            return Err(Error::Unavailable);
        }
        if !self.can_control(key, control, now, permission) {
            return Err(Error::Permission);
        }
        let panel = self
            .panels
            .iter_mut()
            .find(|p| &p.snapshot.key == key)
            .ok_or(Error::NotCurrent)?;
        panel.control_pending = Some(control);
        // Run-key intent only; the station re-checks every gate.
        Ok(panel.snapshot.key.clone())
    }
    pub fn control_failed(&mut self, key: &RunKey) {
        if let Some(panel) = self.panels.iter_mut().find(|p| &p.snapshot.key == key) {
            panel.control_pending = None;
        }
    }
    fn catalog(&mut self, mut snapshot: Snapshot) {
        if !snapshot.details_complete
            && let Some(full) = self
                .results
                .iter()
                .find(|s| s.key == snapshot.key && s.details_complete)
        {
            let mut retained = full.clone();
            retained.observed_age_ms = snapshot.observed_age_ms;
            retained.notification_id = snapshot.notification_id.or(retained.notification_id);
            retained.notification_timestamp_ms = snapshot
                .notification_timestamp_ms
                .or(retained.notification_timestamp_ms);
            snapshot = retained;
        }
        if let Some(old) = self.results.iter().position(|s| s.key == snapshot.key) {
            self.results.remove(old);
        }
        if let (Some(id), Some(time)) =
            (snapshot.notification_id, snapshot.notification_timestamp_ms)
            && !self
                .notices
                .iter()
                .any(|n| n.key == snapshot.key && n.notification_id == id && n.timestamp_ms == time)
        {
            self.notices.push_back(ResultNotice {
                key: snapshot.key.clone(),
                notification_id: id,
                timestamp_ms: time,
                warning: snapshot.outcome != Outcome::Passed,
            });
            while self.notices.len() > MAX_RESULT_LINKS {
                self.notices.pop_front();
            }
        }
        self.results.push_back(snapshot);
        while self.results.len() > MAX_TERMINAL {
            self.results.pop_front();
        }
    }
    pub fn needed_result_details(&mut self) -> Vec<RunKey> {
        let keys = self
            .panels
            .iter()
            .filter(|panel| {
                panel.visible
                    && panel.snapshot.outcome.terminal()
                    && !panel.snapshot.details_complete
                    && !self.requested_details.contains(&panel.snapshot.key)
            })
            .map(|p| p.snapshot.key.clone())
            .collect::<Vec<_>>();
        for key in &keys {
            self.requested_details.push_back(key.clone());
        }
        while self.requested_details.len() > MAX_TERMINAL {
            self.requested_details.pop_front();
        }
        keys
    }
    pub fn history(&self) -> Vec<(RunKey, String, Outcome, Option<i64>)> {
        let mut rows = Vec::new();
        for snapshot in self
            .panels
            .iter()
            .map(|panel| &panel.snapshot)
            .chain(self.results.iter().rev())
        {
            if !rows.iter().any(|(key, _, _, _)| key == &snapshot.key) {
                rows.push((
                    snapshot.key.clone(),
                    snapshot.title.clone(),
                    snapshot.outcome,
                    snapshot.notification_timestamp_ms,
                ));
            }
        }
        rows
    }
    pub fn cached_result(&self, key: &RunKey) -> Option<&Snapshot> {
        self.results
            .iter()
            .find(|s| &s.key == key && s.details_complete)
    }
    /// Retire current facts, not the station/transport or immutable results.
    /// Preserve original ages and payloads; no synthetic time can make old
    /// progress fresh. A new current envelope must explicitly establish it.
    pub fn retire_applied_context(&mut self) {
        for panel in &mut self.panels {
            if !panel.snapshot.outcome.terminal() {
                panel.applied_retired = true;
            }
            panel.cancel_pending = false;
            panel.control_pending = None;
        }
        self.controls.clear();
        self.board_display.clear();
        self.output_cache = OutputCache::default();
        self.release_pending.clear();
        self.unavailable = true;
    }
    pub fn retire_source(&mut self) {
        self.panels.clear();
        self.results.clear();
        self.notices.clear();
        self.expected_scope = None;
        self.board_display.clear();
        self.output_cache = OutputCache::default();
        self.result_error = None;
        self.requested_details.clear();
        self.release_pending.clear();
        self.controls.clear();
        self.unavailable = true;
    }
    pub fn set_source(&mut self, epoch: u64) {
        if epoch != self.source_epoch {
            self.source_epoch = epoch;
            self.panels.clear();
            self.results.clear();
            self.notices.clear();
            self.unavailable = false;
            self.expected_scope = None;
            self.board_display.clear();
            self.output_cache = OutputCache::default();
            self.result_error = None;
            self.requested_details.clear();
            self.release_pending.clear();
            self.controls.clear();
        }
    }
    pub fn set_scope(&mut self, epoch: u64, backend_instance: String, reset_epoch: String) {
        self.set_source(epoch);
        if self.expected_scope.as_ref() != Some(&(backend_instance.clone(), reset_epoch.clone())) {
            self.panels.clear();
            self.results.clear();
            self.notices.clear();
            self.unavailable = false;
            self.expected_scope = Some((backend_instance, reset_epoch));
            self.board_display.clear();
            self.output_cache = OutputCache::default();
            self.result_error = None;
            self.requested_details.clear();
            self.release_pending.clear();
            self.controls.clear();
        }
    }
    pub fn set_surface(&mut self, actions: bool) {
        if self.on_actions == actions {
            return;
        }
        self.on_actions = actions;
        for panel in &mut self.panels {
            if !panel.historical {
                panel.minimized = !actions || panel.manual_minimize;
            }
        }
    }
    pub fn output_display(&self) -> OutputDisplayMap {
        self.output_cache.values()
    }
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }
    pub fn notices(&self) -> &VecDeque<ResultNotice> {
        &self.notices
    }
    pub fn accept(
        &mut self,
        epoch: u64,
        snapshot: Snapshot,
        observed_at: u64,
        now: u64,
    ) -> Result<(), Error> {
        self.accept_inner(epoch, snapshot, observed_at, now, false)
    }
    fn accept_inner(
        &mut self,
        epoch: u64,
        mut snapshot: Snapshot,
        observed_at: u64,
        now: u64,
        historical: bool,
    ) -> Result<(), Error> {
        if epoch != self.source_epoch {
            return Err(Error::Stale);
        }
        if self
            .expected_scope
            .as_ref()
            .is_some_and(|(backend, reset)| {
                backend != &snapshot.key.backend_instance
                    || (!historical && reset != &snapshot.key.reset_epoch)
            })
        {
            return Err(Error::Stale);
        }
        snapshot.validate()?;
        if observed_at > now {
            self.unavailable = true;
            return Err(Error::Invalid);
        }
        let index = self
            .panels
            .iter()
            .position(|p| p.snapshot.key == snapshot.key);
        if let Some(i) = index {
            if snapshot.revision < self.panels[i].snapshot.revision {
                return Err(Error::Stale);
            }
            if snapshot.kind != self.panels[i].snapshot.kind
                || snapshot.origin_client != self.panels[i].snapshot.origin_client
            {
                self.unavailable = true;
                return Err(Error::Conflict);
            }
            if snapshot.revision == self.panels[i].snapshot.revision {
                let mut previous = self.panels[i].snapshot.clone();
                let mut incoming = snapshot.clone();
                previous.observed_age_ms = 0;
                incoming.observed_age_ms = 0;
                if previous.notification_id.is_none() {
                    previous.notification_id = incoming.notification_id;
                }
                if previous.notification_timestamp_ms.is_none() {
                    previous.notification_timestamp_ms = incoming.notification_timestamp_ms;
                }
                // Binding is monotone: an earlier in-flight response may lack
                // the already observed actual notification, but cannot erase it.
                if incoming.notification_id.is_none() {
                    incoming.notification_id = previous.notification_id;
                    snapshot.notification_id = previous.notification_id;
                }
                if incoming.notification_timestamp_ms.is_none() {
                    incoming.notification_timestamp_ms = previous.notification_timestamp_ms;
                    snapshot.notification_timestamp_ms = previous.notification_timestamp_ms;
                }
                if !previous.details_complete || !incoming.details_complete {
                    if previous.compact_result() != incoming.compact_result() {
                        self.unavailable = true;
                        return Err(Error::Conflict);
                    }
                    if previous.details_complete && !incoming.details_complete {
                        let age = snapshot.observed_age_ms;
                        snapshot = previous.clone();
                        snapshot.observed_age_ms = age;
                    }
                } else if previous != incoming {
                    self.unavailable = true;
                    return Err(Error::Conflict);
                }
            }
            // Same-revision polling may update envelope age; it never reopens a
            // dismissed result or an automatically closed live result.
            let first_terminal =
                snapshot.outcome.terminal() && !self.panels[i].snapshot.outcome.terminal();
            let panel = &mut self.panels[i];
            if !snapshot.details_complete && panel.snapshot.details_complete {
                panel.loading_steps = panel
                    .snapshot
                    .steps
                    .iter()
                    .map(|step| (step.id.clone(), step.label.clone()))
                    .collect();
            } else if snapshot.details_complete {
                panel.loading_steps.clear();
            }
            if snapshot.revision > panel.snapshot.revision {
                // The station has published its response to the request.
                panel.control_pending = None;
            }
            if first_terminal {
                panel.cancel_pending = false;
                // Completion closes live progress; recorded results reopen only
                // through an explicit notification/history intent.
                panel.visible = false;
            }
            panel.snapshot = snapshot.clone();
            panel.observed_at_ms = observed_at;
        } else {
            if self.panels.len() >= MAX_ACTIVE + MAX_TERMINAL {
                if let Some(old) = self
                    .panels
                    .iter()
                    .position(|p| p.snapshot.outcome.terminal() && !p.visible)
                {
                    self.panels.remove(old);
                } else {
                    return Err(Error::NoCapacity);
                }
            }
            self.panels.push(Panel {
                snapshot: snapshot.clone(),
                observed_at_ms: observed_at,
                minimized: !self.on_actions,
                visible: !snapshot.outcome.terminal(),
                cancel_pending: false,
                control_pending: None,
                historical: false,
                applied_retired: false,
                loading_steps: Vec::new(),
                manual_minimize: false,
            });
        }
        if snapshot.outcome.terminal() {
            self.catalog(snapshot);
        }
        self.unavailable = false;
        Ok(())
    }
    pub fn minimize(&mut self, key: &RunKey) {
        if let Some(panel) = self.panels.iter_mut().find(|p| &p.snapshot.key == key) {
            panel.minimized = true;
            panel.manual_minimize = true;
        }
    }
    pub fn restore(&mut self, key: &RunKey) {
        if let Some(index) = self
            .panels
            .iter()
            .position(|panel| &panel.snapshot.key == key)
        {
            let mut panel = self.panels.remove(index);
            panel.minimized = false;
            panel.manual_minimize = false;
            panel.visible = true;
            self.panels.push(panel);
        }
    }
    /// Running, paused, cancelling and unknown are never dismissed as finished.
    pub fn dismiss(&mut self, key: &RunKey) -> bool {
        if let Some(panel) = self.panels.iter_mut().find(|p| &p.snapshot.key == key) {
            if panel.snapshot.outcome.terminal() {
                panel.visible = false;
                return true;
            }
            panel.minimized = true;
            panel.manual_minimize = true;
        }
        false
    }
    pub fn can_release(&self, key: &RunKey, now: u64, permission: bool) -> bool {
        !self.unavailable
            && !self.release_pending.contains(key)
            && self
                .panels
                .iter()
                .any(|p| &p.snapshot.key == key && p.can_release(now, permission))
    }
    pub fn request_release(
        &mut self,
        key: &RunKey,
        now: u64,
        permission: bool,
    ) -> Result<RunKey, Error> {
        if !self.can_release(key, now, permission) {
            return Err(Error::Permission);
        }
        if self.release_pending.len() >= MAX_ACTIVE {
            return Err(Error::NoCapacity);
        }
        self.release_pending.push(key.clone());
        Ok(key.clone())
    }
    pub fn release_failed(&mut self, key: &RunKey) {
        self.release_pending.retain(|k| k != key);
    }
    pub fn request_cancel(
        &mut self,
        key: &RunKey,
        now: u64,
        permission: bool,
        api_version: Option<u16>,
    ) -> Result<RunKey, Error> {
        if self.unavailable {
            return Err(Error::Unavailable);
        }
        let panel = self
            .panels
            .iter_mut()
            .find(|p| &p.snapshot.key == key)
            .ok_or(Error::NotCurrent)?;
        if !panel.can_cancel(now, permission, api_version) {
            return Err(Error::Permission);
        }
        panel.cancel_pending = true;
        // This is a run-key intent only. There is no generic command fallback.
        Ok(panel.snapshot.key.clone())
    }
    pub fn cancel_failed(&mut self, key: &RunKey) {
        if let Some(panel) = self.panels.iter_mut().find(|p| &p.snapshot.key == key) {
            panel.cancel_pending = false;
        }
    }
    pub fn tick(&mut self, _now: u64) {
        let panels = &self.panels;
        self.release_pending.retain(|key| {
            panels
                .iter()
                .any(|p| &p.snapshot.key == key && p.snapshot.cold_flow_release_allowed)
        });
    }
    pub fn open_result(&mut self, epoch: u64, snapshot: Snapshot, now: u64) -> Result<(), Error> {
        if epoch != self.source_epoch {
            return Err(Error::Stale);
        }
        if !snapshot.outcome.terminal() || !snapshot.details_complete {
            return Err(Error::Invalid);
        }
        self.accept_inner(epoch, snapshot.clone(), now, now, true)?;
        let panel = self
            .panels
            .iter_mut()
            .find(|p| p.snapshot.key == snapshot.key)
            .ok_or(Error::Unavailable)?;
        panel.historical = true;
        panel.visible = true;
        panel.minimized = false;
        self.restore(&snapshot.key);
        self.result_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod envelope_tests;

#[cfg(test)]
mod applied_context_tests;

#[cfg(test)]
mod control_tests;

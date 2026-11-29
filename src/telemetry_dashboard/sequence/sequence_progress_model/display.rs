//! Panel state and board/output display metadata.
use super::*;

// Only limits unsolicited surfacing of old results; open views never expire.
pub(super) const RECENT_RESULT_WINDOW_MS: u64 = 4000;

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
    pub(super) manual_minimize: bool,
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
    pub(super) fn valid(&self) -> bool {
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
pub(super) struct OutputReceipt {
    pub(super) boot: String,
    pub(super) epoch: u32,
    pub(super) value: bool,
    pub(super) received_at: u64,
    pub(super) source_age_ms: u64,
}

#[derive(Default)]
pub(super) struct OutputCache {
    pub(super) receipts: std::collections::BTreeMap<usize, OutputReceipt>,
    pub(super) generations: std::collections::BTreeMap<String, (String, u32)>,
    pub(super) fences: std::collections::BTreeMap<String, u64>,
    pub(super) query_fences: std::collections::BTreeMap<String, u64>,
    pub(super) last_received: Option<u64>,
}

pub(super) fn output_source(index: usize) -> Option<(&'static str, u32)> {
    Some(match index {
        0 => ("VB", 1),
        1 => ("VB", 2),
        2 => ("VB", 4),
        3 => ("AB", 2),
        4 => ("AB", 4),
        _ => return None,
    })
}

pub(super) fn output_index(watch: &Watch) -> Option<usize> {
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
    pub(super) fn accepts_clock(&self, received: u64) -> bool {
        self.last_received.is_none_or(|old| received >= old)
    }
    pub(super) fn clear_board(&mut self, board: &str) {
        self.receipts
            .retain(|index, _| output_source(*index).is_some_and(|(source, _)| source != board));
    }
    pub(super) fn offer(
        &mut self,
        index: usize,
        row: &BoardDisplay,
        value: bool,
        age: u64,
        received: u64,
    ) {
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
    pub(super) fn observe(
        &mut self,
        boards: &BoardDisplayMap,
        panels: &[Panel],
        received: u64,
    ) -> bool {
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
    pub(super) fn values(&self) -> OutputDisplayMap {
        self.receipts
            .iter()
            .map(|(index, row)| (*index, row.value))
            .collect()
    }
}

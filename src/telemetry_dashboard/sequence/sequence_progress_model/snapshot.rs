//! Run keys, steps, snapshots and run controls.
use super::*;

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
    pub(super) fn finite(&self) -> bool {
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

pub(super) fn complete_details() -> bool {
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
    pub(super) fn memory_bytes(&self) -> usize {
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
    /// Auto cold flow awaiting its release: whether opening PILOT/main is
    /// available now, with the station's reason when not. Absent from older
    /// stations and outside the release hold.
    #[serde(default)]
    pub release: Option<Gate>,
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
    pub(super) fn valid(&self) -> bool {
        let choice = self.hold_choice.as_ref();
        self.key.valid()
            && choice.is_none_or(|c| c.message.len() <= 512)
            && [&self.pause, &self.resume, &self.cancel]
                .into_iter()
                .chain(choice.map(|c| &c.cold_flow))
                .chain(choice.map(|c| &c.dump))
                .chain(self.release.as_ref())
                .all(|gate| gate.reason.as_ref().is_none_or(|r| r.len() <= 512))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
}

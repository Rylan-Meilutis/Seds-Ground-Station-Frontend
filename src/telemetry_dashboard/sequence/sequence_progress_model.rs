//! Versioned observation DTO and UI-only sequence state. No command transport lives here.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

mod snapshot;
pub use snapshot::*;
mod display;
pub use display::*;

pub const VERSION: u16 = 1;
pub const MAX_ACTIVE: usize = 4;
pub const MAX_TERMINAL: usize = 32;
pub const MAX_RESULT_LINKS: usize = 200;
pub const MAX_STEPS: usize = 160;
pub const MAX_WATCH: usize = 8;
pub const MAX_ACTIVE_BYTES: usize = 32 * 1024;
pub const MAX_RESULT_BYTES: usize = 128 * 1024;
pub const MAX_MEMORY_BYTES: usize = 8 * 1024 * 1024;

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
    /// The station's release flag, and its live release gate when it serves one.
    pub fn can_release(&self, key: &RunKey, now: u64, permission: bool) -> bool {
        !self.unavailable
            && !self.release_pending.contains(key)
            && self
                .controls(key)
                .and_then(|c| c.release.as_ref())
                .is_none_or(|gate| gate.allowed)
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

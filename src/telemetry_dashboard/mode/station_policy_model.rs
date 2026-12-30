//! Pure station-policy ownership model; no UI, IO, clock source or serde.
//! Adapters provide validated facts and actual original-owner observations.
use std::collections::{BTreeMap, BTreeSet};
pub const MAX_TTL_MS: u64 = 30_000;
pub fn elapsed(received: f64, now: f64, ttl: u64) -> bool {
    let age = now - received;
    ttl > 0 && ttl <= MAX_TTL_MS && age.is_finite() && (0. ..=ttl as f64).contains(&age)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModePair {
    pub id: String,
    pub mode_id: String,
    pub simulation: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeFacts {
    pub backend_instance: String,
    pub authority_id: String,
    pub principal_context: String,
    pub policy_epoch: Option<String>,
    pub authority_current: bool,
    pub valid_for_ms: u64,
    pub epoch_fencing_supported: bool,
    pub control_origin_required: bool,
    pub control_origin: Option<String>,
    pub admissions_open: bool,
    pub current: Option<ModePair>,
}
impl ModeFacts {
    pub fn fresh(&self, received: f64, now: f64) -> bool {
        elapsed(received, now, self.valid_for_ms)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ObservationFacts {
    pub verified: bool,
    pub original_owner_current: bool,
    pub authority_current: bool,
    pub valid_for_ms: u64,
    pub epoch_fencing_supported: bool,
    pub epoch_known: bool,
    pub current_known: bool,
}
pub fn observation_is_current(
    facts: ObservationFacts,
    received: f64,
    now: f64,
    required: impl FnOnce() -> bool,
) -> bool {
    facts.verified
        && facts.original_owner_current
        && facts.authority_current
        && elapsed(received, now, facts.valid_for_ms)
        && (!required()
            || (facts.epoch_fencing_supported && facts.epoch_known && facts.current_known))
}
/// Installed-domain identity. Availability and ordinary admission are excluded:
/// Closing does not change the applied domain or prevent reading its telemetry.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AppliedIdentity {
    backend: String,
    authority: String,
    principal: String,
    epoch: String,
    target: String,
    mode: String,
    simulation: bool,
}
type EpochKey = (String, String, String, String);
type LineageKey = (String, String, String);
const MAX_RETAINED_EPOCH_BINDINGS: usize = 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
struct PairIdentity {
    target: String,
    mode: String,
    simulation: bool,
}
struct EpochBinding {
    pair: PairIdentity,
    incoherent: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedStamp {
    origin: String,
    generation: u64,
    identity: AppliedIdentity,
}
#[derive(Clone, Debug)]
pub struct IngressContext {
    pub required: bool,
    pub applied: Option<AppliedStamp>,
}
#[derive(Clone, Debug)]
pub struct ObservationTicket {
    origin: String,
    revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    origin: String,
    generation: u64,
    epoch: Option<String>,
    control_origin: Option<String>,
}
impl AppliedStamp {
    pub fn epoch(&self) -> &str {
        &self.identity.epoch
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
}
impl Lease {
    /// Field-presence rule for ordinary forms only; not command authority.
    /// Callers must independently validate the original epoch/auth owner.
    pub fn check_form_origin(&self, required: bool) -> Result<(), String> {
        if required && self.control_origin.is_none() {
            Err("Ordinary form origin is unverified; obtain fresh station metadata.".into())
        } else {
            Ok(())
        }
    }
    pub fn control_origin(&self) -> Option<&str> {
        self.control_origin.as_deref()
    }
    pub fn epoch(&self) -> Option<&str> {
        self.epoch.as_deref()
    }
}
#[derive(Default)]
pub struct Context {
    origin: String,
    authority: Option<String>,
    supported: BTreeSet<(String, String)>,
    authorities: BTreeMap<String, String>,
    unbound_support: BTreeSet<String>,
    origin_required: BTreeSet<(String, String)>,
    unbound_origin_required: BTreeSet<String>,
    generation: u64,
    exhausted: bool,
    observed: Option<(ModeFacts, f64)>,
    expired: bool,
    applied: Option<AppliedStamp>,
    applied_generation: u64,
    applied_exhausted: bool,
    observation_revision: u64,
    observation_exhausted: bool,
    // Never evict known epoch identities: latest-only storage lets an old
    // epoch return with another domain after an intervening epoch or lineage.
    epoch_bindings: BTreeMap<EpochKey, EpochBinding>,
    quarantined_lineages: BTreeSet<LineageKey>,
    protocol_exhausted: bool,
    protocol_error: Option<String>,
}
impl Context {
    fn coherent_pair(&mut self, origin: &str, s: &ModeFacts, received: f64, now: f64) -> bool {
        if self.protocol_exhausted {
            return false;
        }
        let lineage = (
            origin.to_owned(),
            s.backend_instance.clone(),
            s.authority_id.clone(),
        );
        let active_quarantine = self.quarantined_lineages.contains(&lineage);
        let complete = s.authority_current && s.fresh(received, now) && s.epoch_fencing_supported;
        let Some(epoch) = &s.policy_epoch else {
            return !active_quarantine;
        };
        let key = (
            lineage.0.clone(),
            lineage.1.clone(),
            lineage.2.clone(),
            epoch.clone(),
        );
        if self
            .epoch_bindings
            .get(&key)
            .is_some_and(|known| known.incoherent)
        {
            self.quarantined_lineages.insert(lineage);
            return false;
        }
        let Some(pair) = &s.current else {
            return !active_quarantine;
        };
        if !complete {
            return !active_quarantine;
        }
        let identity = PairIdentity {
            target: pair.id.clone(),
            mode: pair.mode_id.clone(),
            simulation: pair.simulation,
        };
        if let Some(known) = self.epoch_bindings.get_mut(&key) {
            if known.pair != identity {
                known.incoherent = true;
                self.quarantined_lineages.insert(lineage);
                return false;
            }
            // Recovery cannot merely restore an old known descriptor/epoch.
            // A trusted genuinely new epoch is required for this lineage.
            return !active_quarantine;
        }
        if self.epoch_bindings.len() >= MAX_RETAINED_EPOCH_BINDINGS {
            self.protocol_exhausted = true;
            return false;
        }
        self.epoch_bindings.insert(
            key,
            EpochBinding {
                pair: identity,
                incoherent: false,
            },
        );
        self.quarantined_lineages.remove(&lineage);
        true
    }
    fn advance_observation(&mut self) {
        match self.observation_revision.checked_add(1) {
            Some(next) => self.observation_revision = next,
            None => self.observation_exhausted = true,
        }
    }
    fn retire_applied(&mut self) {
        self.applied = None;
        match self.applied_generation.checked_add(1) {
            Some(next) => self.applied_generation = next,
            None => self.applied_exhausted = true,
        }
    }
    fn observe_applied(&mut self, origin: &str, s: &ModeFacts, received: f64, now: f64) {
        let changed = self.applied.as_ref().is_some_and(|old| {
            old.origin != origin
                || old.identity.backend != s.backend_instance
                || old.identity.authority != s.authority_id
                || old.identity.principal != s.principal_context
                || s.policy_epoch
                    .as_ref()
                    .is_some_and(|epoch| *epoch != old.identity.epoch)
                || s.current.as_ref().is_some_and(|pair| {
                    pair.id != old.identity.target
                        || pair.mode_id != old.identity.mode
                        || pair.simulation != old.identity.simulation
                })
        });
        if changed {
            self.retire_applied();
        }
        if self.applied_exhausted
            || !s.authority_current
            || !s.epoch_fencing_supported
            || !s.fresh(received, now)
        {
            return;
        }
        let (Some(epoch), Some(pair)) = (&s.policy_epoch, &s.current) else {
            return;
        };
        self.applied = Some(AppliedStamp {
            origin: origin.into(),
            generation: self.applied_generation,
            identity: AppliedIdentity {
                backend: s.backend_instance.clone(),
                authority: s.authority_id.clone(),
                principal: s.principal_context.clone(),
                epoch: epoch.clone(),
                target: pair.id.clone(),
                mode: pair.mode_id.clone(),
                simulation: pair.simulation,
            },
        });
    }
    fn retire(&mut self) {
        self.advance_observation();
        match self.generation.checked_add(1) {
            Some(next) => self.generation = next,
            None => self.exhausted = true,
        }
    }
    fn supported(&self) -> bool {
        self.unbound_support.contains(&self.origin)
            || self
                .authority
                .as_ref()
                .is_some_and(|a| self.supported.contains(&(self.origin.clone(), a.clone())))
    }
    /// A successful, current auth-owned response may tighten support before full
    /// decoding. Malformed descriptors never grant an epoch or operation lease.
    pub fn declare_supported(&mut self, origin: &str, authority: Option<&str>) {
        let authority = authority
            .filter(|a| !a.trim().is_empty() && a.len() <= 256 && !a.chars().any(char::is_control));
        if self.origin == origin
            && authority == self.authority.as_deref()
            && authority.is_some_and(|a| self.supported.contains(&(origin.into(), a.into())))
            && !self.unbound_support.contains(origin)
        {
            return;
        }
        self.retire();
        if self.applied.as_ref().is_some_and(|old| {
            old.origin != origin || authority.is_some_and(|a| a != old.identity.authority)
        }) {
            self.retire_applied();
        }
        if self.origin != origin {
            self.origin = origin.into();
            self.authority = self.authorities.get(origin).cloned();
        }
        self.unbound_support.insert(origin.into());
        if let Some(authority) = authority {
            self.supported.insert((origin.into(), authority.into()));
        }
        self.observed = None;
        self.expired = true;
    }
    /// Origin support can only tighten fallback, never install an epoch/seal.
    pub fn declare_control_origin_required(&mut self, origin: &str, authority: Option<&str>) {
        self.declare_supported(origin, authority);
        let authority = authority
            .filter(|a| !a.trim().is_empty() && a.len() <= 256 && !a.chars().any(char::is_control));
        let known = authority
            .is_some_and(|a| self.origin_required.contains(&(origin.into(), a.into())))
            && !self.unbound_origin_required.contains(origin);
        if known {
            return;
        }
        self.retire();
        self.unbound_origin_required.insert(origin.into());
        if let Some(authority) = authority {
            self.origin_required
                .insert((origin.into(), authority.into()));
        }
    }
    pub fn control_origin_required_for(&self, origin: &str) -> bool {
        self.unbound_origin_required.contains(origin)
            || self.authorities.get(origin).is_some_and(|authority| {
                self.origin_required
                    .contains(&(origin.into(), authority.clone()))
            })
    }
    pub fn generation_label(&self, origin: &str) -> String {
        let required = self.unbound_support.contains(origin)
            || self
                .authorities
                .get(origin)
                .is_some_and(|a| self.supported.contains(&(origin.into(), a.clone())));
        if required {
            format!("fenced:{}:{}", self.generation, self.exhausted)
        } else {
            "legacy".into()
        }
    }
    pub fn observe(&mut self, origin: &str, snapshot: ModeFacts, received: f64, now: f64) {
        self.advance_observation();
        self.protocol_error = None;
        if !self.coherent_pair(origin, &snapshot, received, now) {
            self.retire();
            self.retire_applied();
            self.observed = None;
            self.expired = true;
            self.protocol_error = Some(if self.protocol_exhausted {
                "Station policy identity history exhausted; restart this client before creating operations.".into()
            } else {
                "Station policy is incoherent: an applied epoch was reused for a different mode or execution domain. A fresh coherent epoch is required.".into()
            });
            return;
        }
        self.observe_applied(origin, &snapshot, received, now);
        self.tick(now);
        let changed = self.origin != origin
            || self.authority.as_ref() != Some(&snapshot.authority_id)
            || self.observed.as_ref().is_some_and(|(old, _)| {
                old.principal_context != snapshot.principal_context
                    || old.backend_instance != snapshot.backend_instance
                    || old.policy_epoch != snapshot.policy_epoch
                    || old.control_origin != snapshot.control_origin
                    || (old.admissions_open && !snapshot.admissions_open)
                    || (old.current.is_some()
                        && snapshot.current.is_none()
                        && (self.supported() || snapshot.epoch_fencing_supported))
            });
        // Refinement into a fenced authority retires pre-protocol untagged work.
        let newly_supported = snapshot.epoch_fencing_supported
            && !self
                .supported
                .contains(&(origin.to_owned(), snapshot.authority_id.clone()));
        let newly_origin_required = snapshot.control_origin_required
            && !self
                .origin_required
                .contains(&(origin.into(), snapshot.authority_id.clone()));
        if changed || newly_supported || newly_origin_required {
            self.retire();
        }
        // An unbound first declaration refines to this identity without legacy
        // reopening. A proven different previously known authority is a new lineage.
        let different = self
            .authorities
            .get(origin)
            .is_some_and(|old| old != &snapshot.authority_id);
        if self.unbound_support.remove(origin) && !different {
            self.supported
                .insert((origin.into(), snapshot.authority_id.clone()));
        }
        if self.unbound_origin_required.remove(origin) && !different {
            self.origin_required
                .insert((origin.into(), snapshot.authority_id.clone()));
        }
        if snapshot.control_origin_required {
            self.origin_required
                .insert((origin.into(), snapshot.authority_id.clone()));
        }
        self.origin = origin.into();
        self.authority = Some(snapshot.authority_id.clone());
        self.authorities
            .insert(origin.into(), snapshot.authority_id.clone());
        if snapshot.epoch_fencing_supported {
            self.supported
                .insert((origin.into(), snapshot.authority_id.clone()));
        }
        self.expired = false;
        self.observed = Some((snapshot, received));
        self.tick(now);
    }
    pub fn unavailable(&mut self, origin: &str) {
        self.advance_observation();
        if self
            .applied
            .as_ref()
            .is_some_and(|old| old.origin != origin)
        {
            self.retire_applied();
        }
        if self.origin != origin {
            self.retire();
            self.origin = origin.into();
            self.authority = self.authorities.get(origin).cloned();
        }
        // A failed probe cannot erase a known authority or its sticky support.
        if self.supported() && !self.expired {
            self.retire();
            self.expired = true;
        }
        self.observed = None;
    }
    pub fn tick(&mut self, now: f64) {
        let stale = self
            .observed
            .as_ref()
            .is_some_and(|(s, t)| !s.fresh(*t, now) || !s.authority_current);
        if self.supported() && stale && !self.expired {
            self.retire();
            self.expired = true;
        }
    }
    pub fn capture(&mut self, origin: &str, now: f64) -> Result<Lease, String> {
        self.tick(now);
        if self.exhausted || self.protocol_exhausted {
            return Err("Policy owner identity exhausted; reconnect with a new client.".into());
        }
        if self.origin != origin {
            self.retire();
            self.origin = origin.into();
            self.authority = self.authorities.get(origin).cloned();
            self.observed = None;
            self.expired = false;
        }
        if !self.supported() {
            return Ok(Lease {
                origin: origin.into(),
                generation: self.generation,
                epoch: None,
                control_origin: None,
            });
        }
        let Some((s, t)) = &self.observed else {
            return Err("Refresh station policy before creating an operation.".into());
        };
        if self.expired
            || !s.fresh(*t, now)
            || !s.authority_current
            || !s.epoch_fencing_supported
            || !s.admissions_open
            || s.current.is_none()
        {
            return Err("Station policy admission is unavailable or closed.".into());
        }
        Ok(Lease {
            origin: origin.into(),
            generation: self.generation,
            epoch: Some(s.policy_epoch.clone().ok_or("Policy epoch is unknown")?),
            control_origin: s.control_origin.clone(),
        })
    }
    /// What [`Self::capture`] would answer now, without capturing: no tick,
    /// no retirement, no origin switch. For a hint on the screen only; a
    /// press still captures.
    pub fn admission(&self, origin: &str, now: f64) -> Result<(), String> {
        if self.exhausted || self.protocol_exhausted {
            return Err("Policy owner identity exhausted; reconnect with a new client.".into());
        }
        if self.origin != origin {
            // Capture would switch to this origin with nothing observed yet.
            return if self.required_for(origin) {
                Err("Refresh station policy before creating an operation.".into())
            } else {
                Ok(())
            };
        }
        if !self.supported() {
            return Ok(());
        }
        let Some((s, t)) = &self.observed else {
            return Err("Refresh station policy before creating an operation.".into());
        };
        if self.expired
            || !s.fresh(*t, now)
            || !s.authority_current
            || !s.epoch_fencing_supported
            || !s.admissions_open
            || s.current.is_none()
        {
            return Err("Station policy admission is unavailable or closed.".into());
        }
        s.policy_epoch
            .as_ref()
            .map(|_| ())
            .ok_or_else(|| "Policy epoch is unknown".into())
    }
    pub fn current(&mut self, lease: &Lease, origin: &str, now: f64) -> bool {
        self.capture(origin, now)
            .is_ok_and(|current| current == *lease)
    }
}

impl Context {
    pub fn observation_ticket(&self, origin: &str) -> Result<ObservationTicket, String> {
        if self.observation_exhausted {
            return Err("Mode observation identity exhausted".into());
        }
        Ok(ObservationTicket {
            origin: origin.into(),
            revision: self.observation_revision,
        })
    }
    pub fn observation_current(&self, ticket: &ObservationTicket, origin: &str) -> bool {
        !self.observation_exhausted
            && ticket.origin == origin
            && ticket.revision == self.observation_revision
    }
    pub fn applied_stamp(&self) -> Option<AppliedStamp> {
        (!self.applied_exhausted)
            .then(|| self.applied.clone())
            .flatten()
    }
    pub fn matches_installed(&self, stamp: &AppliedStamp) -> bool {
        !self.applied_exhausted && self.applied.as_ref() == Some(stamp)
    }
    pub fn retire_applied_owner(&mut self) {
        if self.applied.is_some() {
            self.retire_applied();
            self.advance_observation();
        }
    }
    pub fn protocol_error(&self) -> Option<&str> {
        self.protocol_error.as_deref()
    }
    #[cfg(test)]
    pub fn observed_epoch(&self, origin: &str) -> Option<String> {
        (self.origin == origin)
            .then(|| self.observed.as_ref()?.0.policy_epoch.clone())
            .flatten()
    }
    pub fn required_for(&self, origin: &str) -> bool {
        self.unbound_support.contains(origin)
            || self.authorities.get(origin).is_some_and(|authority| {
                self.supported
                    .contains(&(origin.to_owned(), authority.clone()))
            })
    }
    pub fn ingress_context(&self, origin: &str) -> IngressContext {
        IngressContext {
            required: self.required_for(origin),
            applied: self.applied_stamp(),
        }
    }
}
#[cfg(test)]
mod tests;

//! Revision belongs to the actual auth mutation owner; credentials are never logged.
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Revision(AtomicU64);

pub(super) enum Purpose {
    Read,
    Refresh,
    ChangeLogin,
}

pub(super) struct SessionRequest {
    identity: Identity,
    refresh: Option<u64>,
    login: Option<u64>,
}

impl SessionRequest {
    pub(super) fn token(&self) -> Option<&str> {
        self.identity.token()
    }

    pub(super) fn capture(
        revision: &Revision,
        refreshes: &Revision,
        logins: &Revision,
        token: Option<String>,
        purpose: Purpose,
    ) -> Option<Self> {
        // A failed sign-in must leave ongoing page reads usable. Competing
        // sign-ins and outstanding polls retire independently of those reads.
        let advance = |counter: &Revision| {
            counter.invalidate();
            let value = counter.value();
            (value != u64::MAX).then_some(value)
        };
        let (refresh, login) = match purpose {
            Purpose::Refresh => (Some(advance(refreshes)?), None),
            Purpose::ChangeLogin => {
                advance(refreshes)?;
                (None, Some(advance(logins)?))
            }
            Purpose::Read => (None, None),
        };
        Some(Self {
            identity: revision.capture(token)?,
            refresh,
            login,
        })
    }

    pub(super) fn matches(
        &self,
        revision: &Revision,
        refreshes: &Revision,
        logins: &Revision,
        token: Option<&str>,
    ) -> bool {
        revision.matches(&self.identity, token)
            && self.refresh.is_none_or(|seq| seq == refreshes.value())
            && self.login.is_none_or(|seq| seq == logins.value())
    }

    /// The caller matched this request and changed its session under the
    /// mutation mutex. Preserve its place among polls and login attempts.
    pub(super) fn after_change(&self, revision: &Revision, token: Option<String>) -> Option<Self> {
        Some(Self {
            identity: revision.capture(token)?,
            refresh: self.refresh,
            login: self.login,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    revision: u64,
    token: Option<String>,
}
impl Identity {
    pub(crate) fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }
}
impl Revision {
    pub(super) const fn new() -> Self {
        Self(AtomicU64::new(1))
    }
    pub(super) fn value(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    /// Caller holds the existing CURRENT_SESSION mutation mutex.
    pub(super) fn invalidate(&self) {
        let mut old = self.0.load(Ordering::SeqCst);
        while let Some(next) = old.checked_add(1) {
            match self
                .0
                .compare_exchange(old, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return,
                Err(current) => old = current,
            }
        }
    }
    /// Snapshot and validation use that same session mutex, not an observer.
    pub(super) fn capture(&self, token: Option<String>) -> Option<Identity> {
        let revision = self.0.load(Ordering::SeqCst);
        (revision != u64::MAX).then_some(Identity { revision, token })
    }
    pub(super) fn matches(&self, identity: &Identity, token: Option<&str>) -> bool {
        identity.revision != u64::MAX
            && self.0.load(Ordering::SeqCst) == identity.revision
            && identity.token.as_deref() == token
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_aba_retires_original_identity() {
        let revision = Revision::new();
        let first = revision.capture(Some("fixture-a".into())).unwrap();
        assert!(revision.matches(&first, Some("fixture-a")));
        revision.invalidate();
        let other = revision.capture(Some("fixture-b".into())).unwrap();
        revision.invalidate();
        assert!(!revision.matches(&first, Some("fixture-a")));
        assert!(!revision.matches(&other, Some("fixture-b")));
        let current = revision.capture(Some("fixture-a".into())).unwrap();
        assert_eq!(current.token(), Some("fixture-a"));
        assert!(revision.matches(&current, Some("fixture-a")));
    }
    #[test]
    fn anonymous_and_exhausted_identities_fail_closed() {
        let revision = Revision::new();
        let first = revision.capture(None).unwrap();
        assert!(revision.matches(&first, None));
        revision.invalidate();
        assert!(!revision.matches(&first, None));
        revision.0.store(u64::MAX, Ordering::SeqCst);
        revision.invalidate();
        assert!(revision.capture(None).is_none());
        assert!(!revision.matches(&first, None));
    }
}

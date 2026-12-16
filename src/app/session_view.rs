//! Keep page ownership independent of station grants. A session poll or
//! a sign-in can change which pages are visible without replacing the panes.
use super::{AuthSessionStatus, UrlConfig, auth, telemetry_dashboard};
use dioxus::prelude::*;
use std::cell::Cell;

// The station sends an invalidation only. Grants always come from a fresh
// authenticated session read. Older stations continue to use the same poll.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct SessionNotice {
    sequence: u64,
    login: u64,
}

static SESSION_CHANGED: GlobalSignal<SessionNotice> = Signal::global(SessionNotice::default);

pub(crate) fn session_changed() {
    // The login can change between the socket callback and the next render.
    let mut notice = SESSION_CHANGED.write();
    notice.sequence = notice.sequence.wrapping_add(1);
    notice.login = auth::login_generation();
}

thread_local! {
    // A direct /login link goes through the same station gate as /dashboard.
    static OPEN_ACCOUNT: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn request_account() {
    OPEN_ACCOUNT.set(true);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AccessStamp {
    pub(crate) login: u64,
    pub(crate) grants: u64,
}

impl AccessStamp {
    fn current() -> Self {
        Self {
            login: auth::login_generation(),
            grants: 0,
        }
    }

    fn update(
        self,
        login: u64,
        before: Option<&AuthSessionStatus>,
        after: &AuthSessionStatus,
    ) -> Self {
        let changed = self.login != login
            || before.is_some_and(|old| {
                auth::authority_changed(old, after)
                    || old.flightforge_grants != after.flightforge_grants
            });
        Self {
            login,
            grants: if changed {
                self.grants.saturating_add(1)
            } else {
                self.grants
            },
        }
    }
}

type SessionState = Signal<Option<Result<AuthSessionStatus, String>>>;

#[derive(Clone, Copy)]
pub(crate) struct SessionView {
    state: SessionState,
    stamp: Signal<AccessStamp>,
    pub(crate) account_open: Signal<bool>,
    pub(crate) expired: Signal<bool>,
    pub(crate) signing_out: Signal<bool>,
    pub(crate) sign_out_failed: Signal<bool>,
}

fn signed_in(status: &AuthSessionStatus) -> bool {
    status.authenticated && !status.anonymous
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Initial,
    Refresh,
    SignIn,
    SignOut,
}

fn show_expiry(
    before: Option<&AuthSessionStatus>,
    next: &AuthSessionStatus,
    change: Change,
) -> bool {
    change == Change::Refresh && before.is_some_and(signed_in) && !signed_in(next)
}

// A notice can invalidate field grants even if the public session stays the
// same. Coalesce notices during a read. On failure, defer that check to the
// next regular poll for this login instead of retrying in a tight loop.
#[derive(Default)]
struct RefreshQueue {
    reading: bool,
    hinted_login: Option<u64>,
}

impl RefreshQueue {
    fn start(&mut self, hint: Option<u64>, login: u64) -> bool {
        if let Some(generation) = hint {
            if generation != login {
                return false;
            }
            self.hinted_login = hint;
        }
        if self.reading {
            return false;
        }
        self.reading = true;
        true
    }

    fn take_hint(&mut self, login: u64) -> Option<u64> {
        self.hinted_login.take().filter(|id| *id == login)
    }

    fn finish(&mut self, hint: Option<u64>, refreshed: bool) -> bool {
        if self.hinted_login.is_some() {
            // A newer notice arrived after the read started.
            return true;
        }
        if !refreshed {
            self.hinted_login = hint;
        }
        self.reading = false;
        false
    }
}

impl SessionView {
    pub(crate) fn signed_in(self) -> bool {
        self.state
            .read()
            .as_ref()
            .and_then(|s| s.as_ref().ok())
            .is_some_and(signed_in)
    }

    pub(crate) fn open_account(mut self) {
        self.expired.set(false);
        self.account_open.set(true);
    }

    pub(crate) fn sign_out(mut self) {
        if self.signed_in() && !*self.signing_out.peek() {
            self.sign_out_failed.set(false);
            self.signing_out.set(true);
        }
    }

    pub(super) fn note_expiry(mut self) {
        self.expired.set(true);
        self.account_open.set(false);
    }

    pub(super) fn accept(mut self, next: AuthSessionStatus, change: Change) {
        let old = self
            .state
            .peek()
            .as_ref()
            .and_then(|s| s.as_ref().ok())
            .cloned();
        let previous = *self.stamp.peek();
        let stamp = previous.update(auth::login_generation(), old.as_ref(), &next);
        if change == Change::Refresh && previous == stamp && old.as_ref() == Some(&next) {
            return;
        }
        if show_expiry(old.as_ref(), &next, change) {
            self.note_expiry();
        } else if signed_in(&next) || matches!(change, Change::SignIn | Change::SignOut) {
            self.expired.set(false);
        }
        if matches!(change, Change::SignIn | Change::SignOut) {
            self.account_open.set(false);
        }
        if stamp != previous {
            self.stamp.set(stamp);
        }
        // Resource subscriptions capture grants when the socket opens.
        // Refresh those subscriptions when access changes, too.
        let reconnect = old.is_some() && stamp != previous;
        self.state.set(Some(Ok(next)));
        if reconnect {
            telemetry_dashboard::reconnect_and_reseed_after_auth_change();
        }
    }

    async fn refresh(mut self, station_hint: bool) -> bool {
        if *self.signing_out.peek() || self.state.peek().is_none() {
            return false;
        }
        let base = UrlConfig::base_http();
        let Ok(mut check) = auth::SessionCheck::start(&base) else {
            return false;
        };
        let status = check.read(UrlConfig::_skip_tls_verify()).await;
        if UrlConfig::base_http() != base || *self.signing_out.peek() || !check.is_current() {
            return false;
        }
        let expired = check.lost_login()
            || (self.signed_in()
                && self.stamp.peek().login != auth::login_generation()
                && !auth::current_status().authenticated);
        if expired {
            self.note_expiry();
        }
        match status {
            Ok(next) => {
                let before = *self.stamp.peek();
                self.accept(next, Change::Refresh);
                // A saved per-setting grant may change while the public
                // session fields stay identical. Invalidate only the readers
                // in this case. Keep the existing socket and page mounted.
                if station_hint && *self.stamp.peek() == before && self.signed_in() {
                    self.stamp.set(AccessStamp {
                        grants: before.grants.saturating_add(1),
                        ..before
                    });
                }
                true
            }
            // The rejected credential was retired even if the guest request failed.
            Err(error) => {
                if expired {
                    self.state.set(Some(Err(error)));
                }
                false
            }
        }
    }

    // Keep the operation owned by the dashboard if the account panel closes.
    async fn finish_sign_out(mut self) {
        let base = UrlConfig::base_http();
        let skip_tls = UrlConfig::_skip_tls_verify();
        if auth::logout(&base, skip_tls).await.is_err() {
            self.sign_out_failed.set(true);
        } else if UrlConfig::base_http() == base {
            let logout = auth::login_generation();
            let guest = auth::fetch_session_status(&base, skip_tls).await;
            if UrlConfig::base_http() == base && auth::login_generation() == logout {
                match guest {
                    Ok(next) => self.accept(next, Change::SignOut),
                    Err(error) => {
                        // Permission to view as a guest is unknown. Retire the
                        // previous account rather than showing its private data.
                        self.account_open.set(false);
                        self.state.set(Some(Err(error)));
                    }
                }
            }
        }
        self.signing_out.set(false);
    }
}

pub(super) fn use_session_view(state: SessionState) -> SessionView {
    let stamp = use_signal(AccessStamp::current);
    let account_open = use_signal(|| OPEN_ACCOUNT.replace(false));
    let expired = use_signal(|| false);
    let signing_out = use_signal(|| false);
    let sign_out_failed = use_signal(|| false);
    let view = use_context_provider(move || SessionView {
        state,
        stamp,
        account_open,
        expired,
        signing_out,
        sign_out_failed,
    });
    use_effect(move || {
        if signing_out() {
            spawn(view.finish_sign_out());
        }
    });
    let mut last = use_signal(|| *SESSION_CHANGED.peek());
    let mut requests = use_signal(RefreshQueue::default);
    let mut refresh = move |hint: Option<u64>| {
        if !requests.write().start(hint, auth::login_generation()) {
            return;
        }
        spawn(async move {
            loop {
                let hint = requests.write().take_hint(auth::login_generation());
                let refreshed = view.refresh(hint.is_some()).await;
                if !requests.write().finish(hint, refreshed) {
                    break;
                }
            }
        });
    };
    use_effect(move || {
        let event = *SESSION_CHANGED.read();
        if event != *last.peek() {
            last.set(event);
            refresh(Some(event.login));
        }
    });
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(5000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            refresh(None);
        }
    });
    view
}

pub(crate) fn access_stamp() -> AccessStamp {
    if dioxus::core::Runtime::try_current().is_some()
        && let Some(view) = try_consume_context::<SessionView>()
    {
        return (view.stamp)();
    }
    AccessStamp::current()
}

pub(crate) fn use_access_stamp() -> AccessStamp {
    let view = use_hook(try_consume_context::<SessionView>);
    view.map_or_else(AccessStamp::current, |v| (v.stamp)())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer() -> AuthSessionStatus {
        let mut status = AuthSessionStatus {
            authenticated: true,
            ..Default::default()
        };
        status.permissions.view_data = true;
        status
    }

    #[test]
    fn failed_grant_read_waits_for_a_poll_and_retries_until_one_success() {
        let mut queue = RefreshQueue::default();
        for (hinted, ok) in [(Some(8), false), (None, false), (None, true)] {
            assert!(queue.start(hinted, 8));
            let hint = queue.take_hint(8);
            assert_eq!(hint, Some(8));
            assert!(!queue.finish(hint, ok));
        }
        assert!(queue.start(None, 8));
        assert_eq!(queue.take_hint(8), None);
    }

    #[test]
    fn a_notice_delivered_after_switching_logins_cannot_interrupt_the_new_account() {
        let mut queue = RefreshQueue::default();
        assert!(!queue.start(Some(7), 8));
        assert!(queue.start(Some(8), 8));
        assert!(!queue.start(Some(7), 8));
        assert_eq!(queue.take_hint(8), Some(8));
        assert!(!queue.finish(Some(8), true));
    }

    #[test]
    fn a_new_hint_during_a_read_is_not_consumed_by_the_older_reply() {
        for ok in [true, false] {
            let mut queue = RefreshQueue::default();
            assert!(queue.start(None, 7));
            let hint = queue.take_hint(7);
            assert!(!queue.start(None, 7));
            assert!(!queue.start(Some(8), 8));
            assert!(!queue.start(Some(8), 8));
            assert!(queue.finish(hint, ok));
            let next = queue.take_hint(8);
            assert_eq!(next, Some(8));
            assert!(!queue.finish(next, true));
        }
    }

    #[test]
    fn an_ordinary_failure_or_a_new_login_does_not_invalidate_field_grants() {
        for (station_hint, login) in [(None, 7), (Some(7), 8)] {
            let mut queue = RefreshQueue::default();
            assert!(queue.start(station_hint, 7));
            let hint = queue.take_hint(7);
            assert!(!queue.finish(hint, false));
            assert!(queue.start(None, login));
            assert_eq!(queue.take_hint(login), None);
        }
    }

    #[test]
    fn a_permission_refresh_reloads_access_but_preserves_the_login() {
        let before = viewer();
        let s = AccessStamp {
            login: 7,
            grants: 1,
        };
        let mut after = before.clone();
        after.station_name = Some("Lab".to_string());
        assert_eq!(s.update(7, Some(&before), &after), s);
        after.permissions.voice_transmit = true;
        let next = s.update(7, Some(&before), &after);
        assert_eq!(
            next,
            AccessStamp {
                login: 7,
                grants: 2
            }
        );
        let same_name_new_login = next.update(8, Some(&after), &after);
        assert_eq!(
            same_name_new_login,
            AccessStamp {
                login: 8,
                grants: 3
            }
        );
        after.can_edit_simulator_settings = Some(true);
        assert_ne!(next.update(7, Some(&before), &after), next);
    }

    #[test]
    fn notice_only_for_loss_of_an_existing_login() {
        let viewer = viewer();
        let guest = AuthSessionStatus {
            anonymous: true,
            ..Default::default()
        };
        assert!(show_expiry(Some(&viewer), &guest, Change::Refresh));
        assert!(!show_expiry(Some(&viewer), &guest, Change::SignOut));
        assert!(!show_expiry(None, &guest, Change::Initial));
        assert!(!show_expiry(Some(&guest), &guest, Change::Refresh));
        assert!(!show_expiry(Some(&viewer), &viewer, Change::Refresh));
    }

    #[test]
    fn expiry_notice_survives_a_failed_guest_read_and_a_successful_retry() {
        fn probe() -> Element {
            let view = SessionView {
                state: use_signal(|| Some(Err("guest unavailable".to_string()))),
                stamp: use_signal(AccessStamp::current),
                account_open: use_signal(|| true),
                expired: use_signal(|| false),
                signing_out: use_signal(|| false),
                sign_out_failed: use_signal(|| false),
            };
            view.note_expiry();
            let guest = AuthSessionStatus {
                anonymous: true,
                ..Default::default()
            };
            view.accept(guest.clone(), Change::Initial);
            assert!(*view.expired.peek());
            assert!(!*view.account_open.peek());
            view.accept(guest, Change::Refresh);
            assert!(*view.expired.peek());
            rsx! {}
        }
        VirtualDom::new(probe).rebuild_in_place();
    }
}

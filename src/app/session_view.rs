//! Keep page ownership independent of station grants. A session poll or
//! a sign-in can change which pages are visible without replacing the panes.
use super::{AuthSessionStatus, UrlConfig, auth, telemetry_dashboard};
use dioxus::prelude::*;
use std::cell::Cell;

// The station sends an invalidation only. Grants always come from a fresh
// authenticated session read. Older stations continue to use the same poll.
static SESSION_CHANGED: GlobalSignal<u64> = Signal::global(|| 0);
pub(crate) fn session_changed() {
    let mut counter = SESSION_CHANGED.write();
    *counter = counter.wrapping_add(1);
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

    async fn refresh(mut self, station_hint: bool) {
        if *self.signing_out.peek() || self.state.peek().is_none() {
            return;
        }
        let base = UrlConfig::base_http();
        let Ok(mut check) = auth::SessionCheck::start(&base) else {
            return;
        };
        let status = check.read(UrlConfig::_skip_tls_verify()).await;
        if UrlConfig::base_http() != base || *self.signing_out.peek() || !check.is_current() {
            return;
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
            }
            // The rejected credential was retired even if the guest request failed.
            Err(error) if expired => self.state.set(Some(Err(error))),
            Err(_) => {}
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
    let mut reading = use_signal(|| false);
    let mut pending = use_signal(|| false);
    let mut refresh = move |station_hint: bool| {
        if *reading.peek() {
            if station_hint {
                pending.set(true);
            }
            return;
        }
        reading.set(true);
        spawn(async move {
            let mut pushed = station_hint;
            loop {
                pushed |= *pending.peek();
                pending.set(false);
                view.refresh(pushed).await;
                if !*pending.peek() {
                    break;
                }
            }
            reading.set(false);
        });
    };
    use_effect(move || {
        let event = *SESSION_CHANGED.read();
        if event != *last.peek() {
            last.set(event);
            refresh(true);
        }
    });
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(5000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            refresh(false);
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

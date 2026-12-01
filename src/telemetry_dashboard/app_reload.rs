//! The Reload button: start the app over from the station, the same on every
//! platform. The browser reloads the page; the native apps (desktop, iOS,
//! Android) reload their webview's app document, which mounts a fresh virtual
//! dom on the same route (`dioxus_desktop::request_app_reload`, the path a
//! web content process recovery takes). Either way every in-memory view,
//! once-only fetch and signal starts over and reads the station again: the
//! layout, the System overview's diagrams, the vehicle geometry, settings and
//! the rest. What is kept is what the app stores (sign-in, settings, the tab)
//! and, on native, the process (location, proximity and watch bridges, the
//! background rules), which a document reload does not touch.
//!
//! A command being sent is never cut off: while a press is being handled, a
//! command was sent in the last [`COMMAND_SETTLE_MS`], a primary (RRLS)
//! request is still pending or the browser socket still has unsent bytes, the
//! reload waits for it.
use super::*;

/// How long after a command is sent the reload still waits, so the socket
/// writes it (the native socket task, the browser's send buffer) first.
pub(crate) const COMMAND_SETTLE_MS: f64 = 1_500.0;
/// The longest the reload waits for a command before reloading anyway.
const MAX_WAIT_MS: u64 = 5_000;
const POLL_MS: u64 = 100;

/// What may be in flight when the Reload button is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct InFlight {
    /// A command press not yet released or consumed.
    pub press_pending: bool,
    /// Milliseconds since the last command was sent, if any.
    pub since_last_command_ms: Option<f64>,
    /// A primary (RRLS) command request has not answered.
    pub primary_request_pending: bool,
    /// Bytes the browser socket has not sent yet.
    pub socket_buffered: bool,
}

impl InFlight {
    /// Whether a reload now could drop a command.
    pub(crate) fn command_in_flight(&self) -> bool {
        self.press_pending
            || self.primary_request_pending
            || self.socket_buffered
            || self
                .since_last_command_ms
                .is_some_and(|ms| ms < COMMAND_SETTLE_MS)
    }
}

fn in_flight_now() -> InFlight {
    let now = monotonic_now_ms();
    let press_pending = PENDING_COMMAND_PRESS.lock().ok().is_some_and(|pending| {
        pending.as_ref().is_some_and(|press| {
            !press.consumed
                && now - press.started_ms <= COMMAND_MAX_PRESS_RELEASE_MS
                && press.owner.as_ref().is_some_and(CommandOwner::is_current)
        })
    });
    let since_last_command_ms = LAST_COMMAND_ACTIVATION
        .lock()
        .ok()
        .and_then(|last| last.as_ref().map(|(_, at)| now - *at));
    #[cfg(target_arch = "wasm32")]
    let socket_buffered = WS_SENDER
        .peek()
        .as_ref()
        .and_then(|sender| sender.ws.as_ref())
        .is_some_and(|ws| ws.buffered_amount() > 0);
    #[cfg(not(target_arch = "wasm32"))]
    let socket_buffered = false;
    InFlight {
        press_pending,
        since_last_command_ms,
        primary_request_pending: COMMAND_PROXY_MESSAGE.peek().is_some(),
        socket_buffered,
    }
}

/// The platform's full reload. Returns false when it could not be started.
type ReloadEntry = fn(&str) -> bool;

#[cfg(target_arch = "wasm32")]
fn platform_reload(_reason: &str) -> bool {
    web_sys::window().is_some_and(|window| window.location().reload().is_ok())
}

#[cfg(not(target_arch = "wasm32"))]
fn platform_reload(reason: &str) -> bool {
    dioxus_desktop::request_app_reload(reason)
}

/// Starts the full reload once nothing is being sent. `fallback` runs only
/// if the platform cannot reload (no event loop yet): the old in-app refresh.
pub(crate) fn reload_app(reason: &'static str, fallback: impl FnOnce() + 'static) {
    spawn(async move {
        let mut waited = 0;
        while in_flight_now().command_in_flight() && waited < MAX_WAIT_MS {
            if waited == 0 {
                log!("[reload] waiting for the command being sent");
            }
            sleep_ms(POLL_MS).await;
            waited += POLL_MS;
        }
        run_reload(reason, platform_reload, fallback);
    });
}

fn run_reload(reason: &str, entry: ReloadEntry, fallback: impl FnOnce()) {
    log!("[reload] reloading the app ({reason})");
    if !entry(reason) {
        log!("[reload] full reload unavailable; refreshing in place");
        fallback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    fn recorder(ok: bool) -> ReloadEntry {
        fn yes(reason: &str) -> bool {
            CALLS.with(|c| c.borrow_mut().push(reason.to_owned()));
            true
        }
        fn no(reason: &str) -> bool {
            CALLS.with(|c| c.borrow_mut().push(reason.to_owned()));
            false
        }
        if ok { yes } else { no }
    }

    #[test]
    fn the_reload_takes_the_full_reload_entry_and_keeps_the_fallback_for_no_event_loop() {
        CALLS.with(|c| c.borrow_mut().clear());
        let fell_back = std::cell::Cell::new(false);
        run_reload("Reload button", recorder(true), || fell_back.set(true));
        assert_eq!(CALLS.with(|c| c.borrow().clone()), vec!["Reload button"]);
        assert!(
            !fell_back.get(),
            "a started full reload needs no in-place refresh"
        );
        run_reload("Reload button", recorder(false), || fell_back.set(true));
        assert!(fell_back.get(), "no event loop: refresh in place");
    }

    #[test]
    fn a_command_being_sent_holds_the_reload() {
        assert!(!InFlight::default().command_in_flight());
        let sent = |ms| InFlight {
            since_last_command_ms: Some(ms),
            ..InFlight::default()
        };
        assert!(sent(10.0).command_in_flight(), "an Abort just sent");
        assert!(!sent(COMMAND_SETTLE_MS + 1.0).command_in_flight());
        for held in [
            InFlight {
                press_pending: true,
                ..InFlight::default()
            },
            InFlight {
                primary_request_pending: true,
                ..InFlight::default()
            },
            InFlight {
                socket_buffered: true,
                ..InFlight::default()
            },
        ] {
            assert!(held.command_in_flight(), "{held:?}");
        }
    }
}

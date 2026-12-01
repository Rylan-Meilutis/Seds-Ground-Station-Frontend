//! Reloading the app document when the platform kills or blanks the web content.
//!
//! WebKit (iOS, macOS, Linux), WebView2 and the Android WebView run page content
//! in a separate process that the OS may end, typically while the app is in the
//! background. The webview then shows only its background colour. Recovery loads
//! the app document again; when it initializes, the window gets a fresh virtual
//! dom on the same route (see `WebviewInstance::remount_fresh_dom`).

use crate::ipc::UserWindowEvent;
use dioxus_core::VirtualDom;
use dioxus_history::{History, MemoryHistory};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use tao::event_loop::EventLoopProxy;

/// Builds the app's virtual dom again with its root contexts.
pub(crate) type DomFactory = Rc<dyn Fn() -> VirtualDom>;

thread_local! {
    static DOM_FACTORY: RefCell<Option<DomFactory>> = const { RefCell::new(None) };
    static PROXY: RefCell<Option<EventLoopProxy<UserWindowEvent>>> = const { RefCell::new(None) };
}

pub(crate) fn set_dom_factory(factory: DomFactory) {
    DOM_FACTORY.with(|slot| *slot.borrow_mut() = Some(factory));
}

pub(crate) fn dom_factory() -> Option<DomFactory> {
    DOM_FACTORY.with(|slot| slot.borrow().clone())
}

pub(crate) fn set_proxy(proxy: EventLoopProxy<UserWindowEvent>) {
    PROXY.with(|slot| *slot.borrow_mut() = Some(proxy));
}

/// Asks every window to reload its app document because its web content died
/// or came back blank. Call on the main thread (platform callbacks such as
/// WebKit's and WebView2's process-failure signals arrive there). Returns false
/// before the app's event loop exists.
pub fn request_webview_reload(reason: &str) -> bool {
    PROXY.with(|slot| {
        slot.borrow().as_ref().is_some_and(|proxy| {
            proxy
                .send_event(UserWindowEvent::RecoverWebview {
                    id: None,
                    reason: reason.to_string(),
                })
                .is_ok()
        })
    })
}

/// Asks every window to reload its app document because the app requested it
/// (a Reload button): a fresh document and virtual dom on the same route, as
/// after a recovery, so nothing the old dom kept in memory survives. Returns
/// false before the app's event loop exists.
pub fn request_app_reload(reason: &str) -> bool {
    PROXY.with(|slot| {
        slot.borrow().as_ref().is_some_and(|proxy| {
            proxy.send_event(UserWindowEvent::ReloadApp { reason: reason.to_string() }).is_ok()
        })
    })
}

const APP_RELOAD_PREFIX: &str = "requested by the app: ";

/// The reason a requested reload carries through the recovery gate.
pub(crate) fn app_reload_reason(reason: &str) -> String {
    format!("{APP_RELOAD_PREFIX}{reason}")
}

/// The line logged for a reload: a requested one says so, any other is a recovery.
pub(crate) fn reload_log_line(reason: &str) -> String {
    match reason.strip_prefix(APP_RELOAD_PREFIX) {
        Some(asked) => format!("[webview] reloading the app document ({asked})"),
        None => recovery_log_line(reason),
    }
}

/// The line logged when a recovery waits for the app to become active.
pub(crate) fn deferred_log_line(reason: &str) -> String {
    format!("[webview] content process terminated while the app is inactive; reloading when it is active ({reason})")
}

/// The line logged for every recovery.
pub(crate) fn recovery_log_line(reason: &str) -> String {
    format!("[webview] content process terminated, reloading ({reason})")
}

/// When a reload of the app document may run.
///
/// WebKit ends the content process mostly while the app is in the background,
/// and the termination callback then arrives with the app still inactive.
/// Reloading there starts a page the OS is about to suspend (and on iOS asked
/// WebKit for the URL of a page that no longer has one, which panicked inside
/// wry and aborted the app). A request made while the app is inactive waits
/// for the next `Resumed`; requests within `RELOAD_DEBOUNCE` of the last reload
/// (the termination callback plus the foreground blank-page probe) collapse
/// into that reload.
#[derive(Debug)]
pub(crate) struct RecoveryGate<T> {
    active: bool,
    pending: Option<PendingReload>,
    last_reload: Option<T>,
}

/// A deferred reload: which window (`None` = every window) and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingReload {
    pub(crate) window: Option<tao::window::WindowId>,
    pub(crate) reason: String,
}

pub(crate) const RELOAD_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);

impl<T> Default for RecoveryGate<T> {
    fn default() -> Self {
        Self { active: true, pending: None, last_reload: None }
    }
}

impl<T: Copy + std::ops::Sub<T, Output = std::time::Duration>> RecoveryGate<T> {
    /// A window's content died or came back blank. Returns the reload to run now.
    pub(crate) fn request(
        &mut self,
        window: Option<tao::window::WindowId>,
        reason: &str,
        now: T,
    ) -> Option<PendingReload> {
        let request = PendingReload { window, reason: reason.to_string() };
        if !self.active {
            self.pending = Some(match self.pending.take() {
                Some(earlier) if earlier.window != window => PendingReload { window: None, ..earlier },
                Some(earlier) => earlier,
                None => request,
            });
            return None;
        }
        self.fire(request, now)
    }

    /// The app became active (`true`, tao `Resumed`) or inactive (`Suspended`).
    /// Returns a deferred reload to run now.
    pub(crate) fn set_active(&mut self, active: bool, now: T) -> Option<PendingReload> {
        self.active = active;
        if !active {
            return None;
        }
        let pending = self.pending.take()?;
        self.fire(pending, now)
    }

    /// A reload is waiting for the app to become active.
    pub(crate) fn is_deferred(&self) -> bool {
        self.pending.is_some()
    }

    fn fire(&mut self, request: PendingReload, now: T) -> Option<PendingReload> {
        if self.last_reload.is_some_and(|last| now - last < RELOAD_DEBOUNCE) {
            return None;
        }
        self.last_reload = Some(now);
        Some(request)
    }
}

/// Navigation policy for the app document itself: the first load, then only
/// a reload that recovery armed (once per arming).
pub(crate) fn allow_app_document_navigation(loaded_before: bool, reload_armed: &AtomicBool) -> bool {
    !loaded_before || reload_armed.swap(false, Ordering::SeqCst)
}

/// History for the fresh dom after a reload: it opens on the route the old dom showed.
pub(crate) fn carry_route(old: &dyn History) -> Rc<dyn History> {
    Rc::new(MemoryHistory::with_initial_path(old.current_route()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_document_reloads_only_when_recovery_armed_it() {
        let armed = AtomicBool::new(false);
        assert!(allow_app_document_navigation(false, &armed), "first load");
        assert!(!allow_app_document_navigation(true, &armed), "page-initiated reload stays blocked");
        armed.store(true, Ordering::SeqCst);
        assert!(allow_app_document_navigation(true, &armed), "armed recovery reload");
        assert!(!allow_app_document_navigation(true, &armed), "the arming is used up");
    }

    #[test]
    fn the_remounted_app_opens_on_the_route_it_showed() {
        let old = MemoryHistory::default();
        old.push("/settings".to_string());
        assert_eq!(carry_route(&old).current_route(), "/settings");
        assert_eq!(carry_route(&MemoryHistory::default()).current_route(), "/");
    }

    use std::time::Duration;

    /// Seconds since an arbitrary start; the gate only subtracts them.
    #[derive(Clone, Copy, Debug)]
    struct At(u64);
    impl std::ops::Sub for At {
        type Output = Duration;
        fn sub(self, earlier: At) -> Duration {
            Duration::from_millis(self.0.saturating_sub(earlier.0))
        }
    }
    fn reason(reload: Option<PendingReload>) -> Option<String> {
        reload.map(|r| r.reason)
    }

    #[test]
    fn a_termination_in_the_background_waits_for_the_foreground() {
        let mut gate = RecoveryGate::default();
        assert_eq!(gate.set_active(false, At(0)), None);
        assert_eq!(gate.request(None, "web content process terminated", At(1_000)), None);
        assert!(gate.is_deferred());
        assert_eq!(gate.set_active(false, At(2_000)), None, "still inactive");
        assert_eq!(
            reason(gate.set_active(true, At(60_000))).as_deref(),
            Some("web content process terminated")
        );
        assert!(!gate.is_deferred());
        assert_eq!(gate.set_active(true, At(120_000)), None, "nothing left to reload");
    }

    #[test]
    fn a_termination_in_the_foreground_reloads_once() {
        let mut gate = RecoveryGate::default();
        assert_eq!(reason(gate.request(None, "terminated", At(0))).as_deref(), Some("terminated"));
        assert_eq!(gate.request(None, "page blank", At(500)), None, "the probe joins the reload");
        assert_eq!(gate.set_active(true, At(600)), None);
        assert_eq!(reason(gate.request(None, "terminated again", At(10_000))).as_deref(), Some("terminated again"));
    }

    #[test]
    fn repeated_background_terminations_collapse_into_one_reload() {
        let mut gate = RecoveryGate::default();
        gate.set_active(false, At(0));
        for t in [1_000, 2_000, 3_000] {
            assert_eq!(gate.request(None, "terminated", At(t)), None);
        }
        assert!(gate.set_active(true, At(4_000)).is_some());
        assert_eq!(gate.set_active(false, At(4_100)), None);
        assert_eq!(gate.set_active(true, At(4_200)), None, "one reload per termination burst");
    }

    #[test]
    fn every_recovery_logs_the_same_prefix() {
        assert!(recovery_log_line("x").starts_with("[webview] content process terminated, reloading"));
        assert_eq!(reload_log_line("x"), recovery_log_line("x"));
        assert_eq!(
            reload_log_line(&app_reload_reason("Reload button")),
            "[webview] reloading the app document (Reload button)"
        );
    }
}

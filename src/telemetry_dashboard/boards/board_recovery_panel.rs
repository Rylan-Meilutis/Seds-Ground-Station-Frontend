//! Operator-only recovery UI. Polling reads local status; it never issues queries/actions.
use super::board_recovery_guard::{ConnectionBinding, challenge_unexpired, status_age_ms};
use super::board_recovery_model::*;
use super::disabled_reason::{DisabledReason, first_reason};
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde::Serialize;

mod prepare;
use prepare::*;
mod board_views;
pub(in crate::telemetry_dashboard) use board_views::*;
mod tools;
pub(in crate::telemetry_dashboard) use tools::*;

const STATUS: &str = "/api/board-recovery/status";

#[cfg(test)]
use super::network_health::board_display::{health_badge, network_healthy};

#[derive(Clone, Copy)]
struct RecoveryUi {
    snapshot: Signal<Option<Snapshot>>,
    pending: Signal<Option<Pending>>,
    message: Signal<String>,
    status_error: Signal<String>,
    busy: Signal<bool>,
    serial: Signal<u64>,
    display: Signal<super::board_readback_display::DisplayCache>,
    alive: Signal<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}
// One owner per Connectivity page, independent of card count or presentation.
pub(in crate::telemetry_dashboard) fn use_recovery_provider() {
    let mut snapshot = use_signal(|| None::<Snapshot>);
    let mut display = use_signal(super::board_readback_display::DisplayCache::default);
    let mut pending = use_signal(|| None::<Pending>);
    let mut message = use_signal(String::new);
    let mut status_error = use_signal(String::new);
    let busy = use_signal(|| false);
    let mut serial = use_signal(|| 0_u64);
    use_future(move || async move {
        loop {
            let n = serial.peek().wrapping_add(1);
            serial.set(n);
            let result = read_status_classified().await;
            if *serial.peek() == n {
                match result {
                    Ok(fresh) => {
                        let older = snapshot
                            .peek()
                            .as_ref()
                            .is_some_and(|current| older_same_authority(&fresh, current))
                            || pending.peek().as_ref().is_some_and(|current| {
                                older_same_authority(&fresh, &current.snapshot)
                            });
                        if older {
                            #[cfg(target_arch = "wasm32")]
                            gloo_timers::future::TimeoutFuture::new(1000).await;
                            #[cfg(not(target_arch = "wasm32"))]
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            continue;
                        }
                        display.write().observe(
                            &fresh.status,
                            &fresh.binding,
                            fresh.received,
                            super::monotonic_now_ms(),
                        );
                        if pending.peek().as_ref().is_some_and(|p| {
                            !p.valid(&fresh) && (p.locally_live() || !p.same_origin(&fresh))
                        }) {
                            pending.set(None);
                            message.set("Confirmation cancelled: board/session changed or ticket expired. No automatic retry.".into());
                        }
                        snapshot.set(Some(fresh));
                        status_error.set(String::new());
                    }
                    Err(error) => {
                        if !error.transient {
                            snapshot.set(None);
                            display.set(Default::default());
                            pending.set(None);
                        }
                        if pending.peek().as_ref().is_some_and(|pending| {
                            pending.snapshot.binding != ConnectionBinding::current()
                        }) {
                            pending.set(None);
                        }
                        status_error.set(error.message);
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(1000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
    let retire_alive = super::recording_download::use_export_lifetime();
    let alive = use_signal(|| retire_alive.clone());
    use_hook(move || {
        super::mode_live_view::register_recovery(retire_alive, move || {
            let mut snapshot = snapshot;
            let mut display = display;
            let mut pending = pending;
            let mut busy = busy;
            let mut serial = serial;
            if snapshot.try_peek().is_err() {
                return;
            }
            let next = serial.peek().wrapping_add(1);
            serial.set(next);
            snapshot.set(None);
            display.set(Default::default());
            pending.set(None);
            busy.set(false);
        })
    });
    use_context_provider(|| RecoveryUi {
        snapshot,
        pending,
        message,
        status_error,
        busy,
        serial,
        display,
        alive,
    });
}
pub(in crate::telemetry_dashboard) fn cycle_modal_focus(id: &str, backwards: bool) {
    let id = serde_json::to_string(id).expect("static modal id");
    let shift = if backwards { "-1" } else { "1" };
    super::js_eval(&format!(
        "(()=>{{const d=document.getElementById({id});if(!d)return;const a=[...d.querySelectorAll('button:not([disabled]),a[href],summary,input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]')].filter(e=>e.tabIndex>=0&&e.getClientRects().length);if(a.length){{const i=a.indexOf(document.activeElement);a[(i+{shift}+a.length)%a.length].focus();}}}})()"
    ));
}
fn connected(ui: RecoveryUi, ws_connected: bool) -> bool {
    ws_connected
        && ui
            .snapshot
            .read()
            .as_ref()
            .is_some_and(|snapshot| snapshot.binding == ConnectionBinding::current())
}
/// What the board's State line shows. Abort (latched, reported or pushed) and
/// a required recovery are unhealthy; no state, a paused AV-bay query or a
/// readback that is not fresh is stale. Only a fresh, non-aborted state is healthy.
pub(super) fn state_health(
    state: &str,
    fresh: bool,
    abort_latched: Option<bool>,
    recovery_required: bool,
    abort_pushed: bool,
    queries_paused: bool,
) -> (super::network_health::board_display::Health, String) {
    use super::network_health::board_display::Health;
    let aborted = abort_latched == Some(true) || state == "Aborted" || abort_pushed;
    if aborted || recovery_required {
        let label = match (state.is_empty() || state == "Aborted", aborted) {
            (true, _) => "Aborted".to_string(),
            (false, true) => format!("{state} · abort latched"),
            (false, false) => format!("{state} · recovery required"),
        };
        return (Health::Unhealthy, label);
    }
    if state.is_empty() {
        return (Health::Stale, "Unknown".into());
    }
    if queries_paused {
        return (Health::Stale, format!("{state} · status queries paused"));
    }
    if !fresh {
        return (Health::Stale, format!("{state} · not current"));
    }
    (Health::Healthy, state.to_string())
}

#[cfg(test)]
mod tests;

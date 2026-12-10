//! ABORT: every press is sent, or the button says why not.
//!
//! The shell script (`static/activation_gesture_guard.js`) turns one press on a
//! `data-abort-press` button, however long it is held, into one click. Here that
//! click is sent without the press time limit, the repeat limit and the
//! confirmation of the other commands. It goes to the station on the screen,
//! with the connection of this moment: a reconnect during the press does not
//! lose it. The station decides again.
use super::{
    ACTION_POLICY_SIGNAL, COMMAND_PROXY_MESSAGE, COMMAND_PROXY_STATUS, COMMAND_SEND_ERROR,
    CommandOwner, LAST_COMMAND_ACTIVATION, PENDING_COMMAND_PRESS, WS_SENDER, auth, command_owner,
};
use dioxus::prelude::*;

pub(in crate::telemetry_dashboard) const COMMAND: &str = "Abort";
const SHOWN_MS: u64 = 15_000;
const STEP_MS: u64 = 500;

#[derive(Clone, Default)]
struct Notice {
    /// Counts the presses that were not sent.
    not_sent: u32,
    shown: u32,
    text: Option<String>,
}
static NOTICE: GlobalSignal<Notice> = Signal::global(Notice::default);

/// The text an ABORT button shows in place of its label.
pub(in crate::telemetry_dashboard) fn notice() -> Option<String> {
    NOTICE.read().text.clone()
}

/// `data-abort-press` of an ABORT button; None for every other command.
pub(in crate::telemetry_dashboard) fn marker(cmd: &str) -> Option<String> {
    (cmd == COMMAND).then(|| NOTICE.read().not_sent.to_string())
}

/// ABORT is on the page for an account that may send it, also while the RRLS
/// has no link to the primary: the press then says so.
pub(in crate::telemetry_dashboard) fn on_page() -> bool {
    auth::can_send_command(COMMAND) || auth::may_send_without_link(COMMAND)
}

fn show(text: String, not_sent: bool) {
    super::log(&format!("[CMD] {text}"));
    let shown = {
        let mut notice = NOTICE.write();
        notice.not_sent = notice.not_sent.wrapping_add(u32::from(not_sent));
        notice.shown = notice.shown.wrapping_add(1);
        notice.text = Some(text);
        notice.shown
    };
    dioxus::core::spawn_forever(async move {
        // Only time on the screen counts: nobody read it on a hidden page.
        let mut left_ms = SHOWN_MS;
        while left_ms > 0 {
            super::sleep_ms(STEP_MS).await;
            if NOTICE.peek().shown != shown {
                return;
            }
            if super::dashboard_page_visible() {
                left_ms = left_ms.saturating_sub(STEP_MS);
            }
        }
        NOTICE.write().text = None;
    });
}

/// The Abort in the station's latest report; the outer None before the first one.
static LATEST_ABORT: std::sync::Mutex<Option<Option<u64>>> = std::sync::Mutex::new(None);

/// A new operator Abort in the station's own progress (`abort_progress`) settles
/// the text. One that was there before the link broke is not new.
pub(in crate::telemetry_dashboard) fn watch_progress(now: &super::BoardAbortSnapshot) {
    let epoch = now.abort_progress.as_ref().map(|progress| progress.epoch);
    let Ok(mut latest) = LATEST_ABORT.lock() else {
        return;
    };
    let before = latest.replace(epoch);
    if epoch.is_none() || before.is_none_or(|before| before == epoch) {
        return;
    }
    if NOTICE.peek().text.is_some() {
        NOTICE.write().text = None;
    }
    super::js_eval("window.__gs26AbortConfirmed?.()");
}

pub(in crate::telemetry_dashboard) fn not_sent(reason: &str) {
    super::clear_command_feedback_latches();
    show(
        format!("ABORT not sent: {}", reason.trim_end_matches('.')),
        true,
    );
}

/// It may have left this device: never "not sent".
fn not_confirmed(reason: &str) {
    show(
        format!(
            "ABORT not confirmed: {}. Press again",
            reason.trim_end_matches('.')
        ),
        false,
    );
}

/// The native connection dropped this command after it was queued.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) fn lost_in_connection(owner: &CommandOwner, written: bool) {
    if owner.command() != COMMAND {
    } else if written {
        not_confirmed("the connection to the station broke");
    } else {
        not_sent("the connection to the station changed");
    }
}

/// The native connection ended with these commands still queued. Closing the
/// queue first leaves no gap: a press from now on is refused by the sender.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) fn lost_with_queue(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<super::QueuedCommand>,
) {
    rx.close();
    while let Ok(queued) = rx.try_recv() {
        lost_in_connection(&queued.owner, false);
    }
}

fn sent() {
    *COMMAND_SEND_ERROR.write() = None;
    if NOTICE.peek().text.is_some() {
        NOTICE.write().text = None;
    }
    super::schedule_action_policy_resync();
}

pub(in crate::telemetry_dashboard) fn press() {
    if let Ok(mut pending) = PENDING_COMMAND_PRESS.lock()
        && let Some(press) = pending.as_mut()
        && press.command == COMMAND
    {
        press.consumed = true;
    }
    if let Err(reason) = send() {
        not_sent(&reason);
    }
}

fn send() -> Result<(), String> {
    if !auth::can_send_command(COMMAND) {
        return Err(auth::primary_proxy_unavailable_reason(COMMAND)
            .unwrap_or_else(|| "your account may not send it".into()));
    }
    if !super::action_policy_control_enabled(&ACTION_POLICY_SIGNAL.read(), COMMAND) {
        return Err(ACTION_POLICY_SIGNAL
            .read()
            .controls
            .iter()
            .find(|control| control.cmd == COMMAND)
            .and_then(|control| control.disabled_reason.clone())
            .unwrap_or_else(|| "the station has switched it off".into()));
    }
    let owner = CommandOwner::capture(COMMAND)?;
    let via_primary = auth::command_uses_primary_proxy(&auth::current_status(), COMMAND);
    if via_primary {
        send_to_primary(owner.clone());
    } else {
        // The native queue also accepts commands while the socket is still
        // connecting, and drops them if that fails.
        #[cfg(not(target_arch = "wasm32"))]
        if !super::FRONTEND_NETWORK_METRICS_STATE
            .lock()
            .is_ok_and(|state| state.ws_connected)
        {
            return Err("no connection to the station".into());
        }
        let sender = WS_SENDER.read().clone();
        sender
            .ok_or("no connection to the station")?
            .send_owned(owner.clone())
            .map_err(|error| format!("no connection to the station ({error})"))?;
        sent();
    }
    if let Ok(mut last) = LAST_COMMAND_ACTIVATION.lock() {
        *last = Some((owner, super::monotonic_now_ms()));
    }
    Ok(())
}

// Not bound to the component: leaving the page must not cancel the request.
fn send_to_primary(owner: CommandOwner) {
    *COMMAND_PROXY_MESSAGE.write() =
        Some("Abort: submitting to RRLS; primary acceptance is pending.".into());
    dioxus::core::spawn_forever(async move {
        let result = command_owner::post_primary(&owner).await;
        *COMMAND_PROXY_MESSAGE.write() = None;
        match result {
            Ok(status) => {
                auth::update_command_proxy(Some(status.clone()));
                *COMMAND_PROXY_STATUS.write() = Some(status);
                sent();
            }
            // The station answered and refused it.
            Err(error) if error.starts_with("HTTP ") => not_sent(&error),
            Err(error) => not_confirmed(&error),
        }
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "abort_press_tests.rs"]
mod tests;

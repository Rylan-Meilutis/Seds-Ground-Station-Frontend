//! ABORT: every press is sent, or the button says why not.
//!
//! The shell script (`static/activation_gesture_guard.js`) turns one press on a
//! `data-abort-press` button, however long it is held, into one click. Here that
//! click is sent without the press time limit, the repeat limit and the
//! confirmation of the other commands. It goes to the station on the screen,
//! with the connection of this moment: a reconnect during the press does not
//! lose it. The station decides again.
//!
//! When the socket does not take the press (not connected, still connecting,
//! or closed), the press goes once over `POST /api/command` instead, with the
//! same session (Rylan, 2026-12-30). Never both: HTTP is used only after the
//! socket refused this press, so nothing of it is on the socket. Never again:
//! no retry and no timer; only a new press by the operator sends again. No
//! other command has this fallback.
use super::{
    COMMAND_PROXY_MESSAGE, COMMAND_PROXY_STATUS, COMMAND_SEND_ERROR, CommandOwner,
    LAST_COMMAND_ACTIVATION, PENDING_COMMAND_PRESS, WS_SENDER, auth, command_owner,
};
use dioxus::prelude::*;

pub(in crate::telemetry_dashboard) const COMMAND: &str = "Abort";
const SHOWN_MS: u64 = 15_000;
const STEP_MS: u64 = 500;
/// The RRLS took the press, but has no main station. Not "sent": its reply is the
/// same whether its own radio sent anything or not. The fill system is wired to
/// the main station.
const NO_MAIN_STATION: &str = "ABORT not confirmed by the main station. This station cannot reach the Valve Board and Actuator Board itself. Press again, and use the main station's ABORT.";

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
    let text = NOTICE.read().text.clone();
    text.or_else(|| rrls_outcome(COMMAND_PROXY_STATUS.read().as_ref()?))
}

/// What became of the last ABORT on an RRLS, whoever pressed it. It stays until
/// the main station accepts one or another request replaces it.
fn rrls_outcome(status: &auth::CommandProxyStatus) -> Option<String> {
    let abort = |request: &&auth::CommandProxyRequest| request.operation == COMMAND;
    let pending = status.pending.as_ref().filter(abort);
    let request = pending.or(status.last.as_ref().filter(abort))?;
    let reason = request
        .error
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    if request.primary_accepted || (pending.is_some() && reason.is_none()) {
        return None;
    }
    Some(match (request.phase.as_str(), reason) {
        ("local_stop_retained", _) => NO_MAIN_STATION.into(),
        // The station's own text about this ABORT.
        (_, Some(reason)) if reason.starts_with("ABORT") => reason.into(),
        ("rejected_by_primary", reason) => format!(
            "ABORT refused by the main station: {}",
            reason.unwrap_or("no reason given")
        ),
        ("denied", Some(reason)) => format!("ABORT not confirmed by the main station: {reason}"),
        _ => "ABORT not confirmed by the main station. Press again.".into(),
    })
}

/// `data-abort-press` of an ABORT button; None for every other command.
pub(in crate::telemetry_dashboard) fn marker(cmd: &str) -> Option<String> {
    (cmd == COMMAND).then(|| NOTICE.read().not_sent.to_string())
}

/// The line an ABORT button shows while its press would go over HTTP.
pub(in crate::telemetry_dashboard) const HTTP_ONLY_LINE: &str = "No live link: one try over HTTP";

/// Whether a press on ABORT goes out now: the account may send it. There is
/// always a path: an RRLS forwards it to the main station; otherwise the
/// socket, or once over HTTP when the socket does not take it. Never the
/// station's policy: neither its Abort control (`enabled`, `disabled_reason`)
/// nor the switch for all software controls holds a manual ABORT back, and
/// the station decides again. An RRLS without a link to the main station
/// serves a policy that disables everything; it takes ABORT all the same.
/// The error is the reason a press says "ABORT not sent: (reason)".
pub(in crate::telemetry_dashboard) fn abort_sendable() -> Result<(), String> {
    if !auth::can_send_command(COMMAND) {
        return Err("your account may not send it".into());
    }
    Ok(())
}

/// The line beside the ABORT label: what [`CommandOwner::capture`] would
/// refuse ([`command_owner::capture_refusal`], without capturing), else
/// [`HTTP_ONLY_LINE`] while the socket would not take a press. None for an
/// account that may not send ABORT, which does not see it. Only an
/// informational line: ABORT is never greyed out or disabled (Rylan,
/// 2026-12-29), it stays red with its ring and bloom and takes every press,
/// and a press that cannot go out says "ABORT not sent: (reason)".
pub(in crate::telemetry_dashboard) fn unsent_reason() -> Option<String> {
    if !auth::can_send_command(COMMAND) {
        return None;
    }
    let http_only = !auth::command_uses_primary_proxy(&auth::current_status(), COMMAND)
        && !socket_takes_a_press();
    let reason = command_owner::capture_refusal(COMMAND)
        .or_else(|| http_only.then(|| HTTP_ONLY_LINE.to_owned()));
    reason.map(|reason| {
        let mut chars = reason.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    })
}

/// Whether [`send`] would hand a press to the socket now: the same checks it
/// makes (the native connection state, then a sender), so the HTTP line
/// matches what a press does. The connection signal is read only so the
/// line updates when it changes.
fn socket_takes_a_press() -> bool {
    let _ = *super::WS_CONNECTED_SIGNAL.read();
    #[cfg(not(target_arch = "wasm32"))]
    if !super::FRONTEND_NETWORK_METRICS_STATE
        .lock()
        .is_ok_and(|state| state.ws_connected)
    {
        return false;
    }
    WS_SENDER.read().is_some()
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
    PRESSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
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
    abort_sendable()?;
    let owner = CommandOwner::capture(COMMAND)?;
    let via_primary = auth::command_uses_primary_proxy(&auth::current_status(), COMMAND);
    if via_primary {
        send_to_primary(owner.clone());
    } else if let Err(socket) = send_to_socket(&owner) {
        // The socket refused this press, so none of it is there: the one
        // HTTP try cannot double it.
        send_over_http(owner.clone(), socket);
    } else {
        sent();
    }
    if let Ok(mut last) = LAST_COMMAND_ACTIVATION.lock() {
        *last = Some((owner, super::monotonic_now_ms()));
    }
    Ok(())
}

/// Hands the press to the socket, or says why it did not take it. An error
/// means nothing of this press is on the socket: no sender, the native
/// connection not connected (its queue would also take a press while
/// connecting, and drop it if that fails: refused here, so the press goes
/// over HTTP only), or the sender refused it (a browser socket not open).
fn send_to_socket(owner: &CommandOwner) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    if !super::FRONTEND_NETWORK_METRICS_STATE
        .lock()
        .is_ok_and(|state| state.ws_connected)
    {
        return Err("not connected".into());
    }
    let sender = WS_SENDER.read().clone();
    sender.ok_or("not connected")?.send_owned(owner.clone())
}

/// What became of the one HTTP try of a press.
#[derive(Debug, PartialEq)]
enum HttpOutcome {
    /// The station accepted it: the button's text.
    Accepted(String),
    /// The button's text, and whether the press is counted as not sent.
    Show(String, bool),
    /// An RRLS answered with its proxy status (the app did not know yet that
    /// it is one): shown as for a forwarded ABORT ([`rrls_outcome`]).
    Proxy(auth::CommandProxyStatus),
}

/// An RRLS's `CommandProxyStatus` reply, else None.
fn proxy_status(text: &str) -> Option<auth::CommandProxyStatus> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value.get("supported")?;
    serde_json::from_value(value).ok()
}

/// What the button shows after the one HTTP try. "Accepted" is the station's
/// answer only: never that a board has it (the station's Abort progress says
/// that).
fn http_outcome(
    result: Result<command_owner::CommandReply, command_owner::PostFailure>,
) -> HttpOutcome {
    use HttpOutcome::Show;
    use command_owner::PostFailure;
    let trim = |text: &str| text.trim_end_matches('.').to_owned();
    match result {
        // A local station (demo, replay) answered inside the app: nothing left.
        Ok(reply) if reply.local => Show(
            format!("ABORT not sent: {}", trim(&reply.excerpt(200))),
            true,
        ),
        Ok(reply) if (200..300).contains(&reply.status) => {
            if let Some(status) = proxy_status(&reply.text) {
                return HttpOutcome::Proxy(status);
            }
            let detail = reply.excerpt(160);
            let detail = if detail.is_empty() || detail.starts_with(['{', '[']) {
                String::new()
            } else {
                format!(": {}", trim(&detail))
            };
            HttpOutcome::Accepted(format!(
                "ABORT sent over HTTP, station accepted (HTTP {}){detail}",
                reply.status
            ))
        }
        // The station may have acted: overloaded, timed out, or failed late.
        Ok(reply) if matches!(reply.status, 408 | 429) || reply.status >= 500 => Show(
            format!(
                "ABORT not confirmed: HTTP {} from the station. Press again",
                reply.status
            ),
            false,
        ),
        Ok(reply) => {
            let detail = reply.excerpt(160);
            let detail = if detail.is_empty() {
                "no reason given".into()
            } else {
                trim(&detail)
            };
            Show(
                format!("ABORT refused over HTTP (HTTP {}): {detail}", reply.status),
                true,
            )
        }
        Err(PostFailure::NotSent(reason)) => Show(format!("ABORT not sent: {}", trim(&reason)), true),
        Err(PostFailure::NoConnection(error)) => Show(
            format!(
                "ABORT not sent: no connection to the station, also not over HTTP ({})",
                trim(&error)
            ),
            true,
        ),
        Err(PostFailure::Unknown(error)) => Show(
            format!(
                "ABORT not confirmed: no answer over HTTP ({}). Press again",
                trim(&error)
            ),
            false,
        ),
        Err(PostFailure::Retired(_)) => Show(
            "ABORT not confirmed: the station, login or connection changed while it was out over HTTP. Press again".into(),
            false,
        ),
        Err(PostFailure::TimedOut) => Show(
            "ABORT not confirmed: no answer over HTTP within 15 s. Press again".into(),
            false,
        ),
    }
}

/// Counts ABORT presses, so that a late HTTP answer never replaces what a
/// newer press shows.
static PRESSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The one HTTP try of a press the socket did not take. Not bound to the
/// component: leaving the page must not cancel it. Sent once; nothing here
/// sends it again. Its answer is shown only while no newer ABORT press was
/// made: after one it is only logged, and changes neither that press's text
/// nor its feedback.
fn send_over_http(owner: CommandOwner, socket: String) {
    use std::sync::atomic::Ordering;
    let press = PRESSES.load(Ordering::SeqCst);
    super::log(&format!(
        "[CMD] Abort: socket did not take the press ({socket}); one POST /api/command"
    ));
    show("ABORT sending over HTTP (no live link)".into(), false);
    dioxus::core::spawn_forever(async move {
        let outcome = http_outcome(command_owner::post_command(&owner).await);
        if PRESSES.load(Ordering::SeqCst) != press {
            super::log(&format!(
                "[CMD] Earlier ABORT press over HTTP (a newer press is shown): {outcome:?}"
            ));
            return;
        }
        match outcome {
            HttpOutcome::Proxy(status) => {
                auth::update_command_proxy(Some(status.clone()));
                *COMMAND_PROXY_STATUS.write() = Some(status);
                sent();
            }
            HttpOutcome::Accepted(text) => {
                *COMMAND_SEND_ERROR.write() = None;
                super::schedule_action_policy_resync();
                show(text, false);
            }
            HttpOutcome::Show(text, not_sent) => {
                if not_sent {
                    super::clear_command_feedback_latches();
                }
                show(text, not_sent);
            }
        }
    });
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
#[path = "abort_press_http_tests.rs"]
mod http_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "abort_press_tests.rs"]
mod tests;

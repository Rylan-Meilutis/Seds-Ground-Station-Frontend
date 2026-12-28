//! Voice chat with the phone app in the background (docs/media-and-dashboard.md,
//! "Voice in the background").
//!
//! The voice page (`station_ui/scripts/voice.js`) posts
//! `{"type":"gs26-voice-call","active":bool}` when the call starts (joined,
//! and still on while it rejoins after a drop) and ends (Leave voice, a kick,
//! a disable, signing out). Only while it is on:
//!
//! * Android: `VoiceCallBridge` starts `VoiceCallService`, a foreground
//!   service of type `microphone` with its ongoing "In a voice call"
//!   notification, so Android 14+ keeps the web view's microphone and this
//!   process running in the background. It stops when the call ends or the
//!   user swipes the app away, and is never restarted.
//! * iOS: nothing to start here. The `audio` background mode keeps the app
//!   running while WebKit records; the page parks its microphone (muted)
//!   instead of closing it while it rejoins in the background.
//!
//! The camera stays foreground-only. Nothing here is stored: a relaunched
//! app starts no service.

//!
//! Start and stop requests go to the platform in the order they were made,
//! on one worker thread (`Worker`), so a quick join-and-leave never leaves the
//! notification up. A start the platform refused (the app was not in front)
//! is asked again when the app comes back to the foreground (`resumed`). The
//! call ends when the voice frame goes (`frame_gone`: unmounted, reloaded, or
//! switched to another station) or the dashboard signs out.

use std::collections::BTreeSet;
use std::sync::Mutex;

/// The dashboard frames whose page is in a call: the service runs while
/// any is, so one frame's "inactive" never stops another's call.
static CALLS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Whether this platform runs a native service for a call in the background.
pub(crate) const fn runs_service(platform: &str) -> bool {
    matches!(platform.as_bytes(), b"android")
}

/// A request to the platform, carried out in order (`Worker`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Start,
    Stop,
}

/// The page's `gs26-voice-call` message from dashboard frame `frame`;
/// anything else is ignored.
pub(crate) fn page_message(frame: &str, message: &serde_json::Value) {
    if message["type"] != "gs26-voice-call" {
        return;
    }
    if let Some(active) = message["active"].as_bool() {
        change(|calls| {
            if active {
                calls.insert(frame.to_owned());
            } else {
                calls.remove(frame);
            }
        });
    }
}

/// The dashboard has no signed-in session: no call can be on.
pub(crate) fn signed_out() {
    change(BTreeSet::clear);
}

/// Dashboard frame `frame` was removed, reloaded or pointed at another
/// station: a call its page held is over.
pub(crate) fn frame_gone(frame: &str) {
    change(|calls| {
        calls.remove(frame);
    });
}

/// The app came back to the foreground: a start the platform refused while
/// it was in the background is asked again (a no-op while the service runs).
/// The browser build has no app lifecycle.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn resumed() {
    if !lock().is_empty() {
        send(Request::Start);
    }
}

fn lock() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    CALLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Applies `edit` to the frames in a call and starts or stops the service
/// when whether any is in a call changed; returns whether it did.
fn change(edit: impl FnOnce(&mut BTreeSet<String>)) -> bool {
    let mut calls = lock();
    let was = !calls.is_empty();
    edit(&mut calls);
    let active = !calls.is_empty();
    if was == active {
        return false;
    }
    crate::debug_log::append(&format!(
        "[voice-call] {}",
        if active {
            "call on: background voice kept"
        } else {
            "call ended: background voice released"
        }
    ));
    // Queued under the lock: the requests keep the order of the changes.
    send(if active {
        Request::Start
    } else {
        Request::Stop
    });
    true
}

/// One thread carries out the requests in order (JNI calls into the activity
/// and service, off the UI thread).
fn send(request: Request) {
    if !runs_service(crate::native_voice_audio::platform()) && !cfg!(test) {
        return;
    }
    static WORKER: Mutex<Option<std::sync::mpsc::Sender<Request>>> = Mutex::new(None);
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if worker.as_ref().is_some_and(|tx| tx.send(request).is_ok()) {
        #[cfg(test)]
        platform::SENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<Request>();
    let spawned = std::thread::Builder::new()
        .name("gs26-voice-call".into())
        .spawn(move || {
            while let Ok(request) = rx.recv() {
                platform::apply(request);
            }
        });
    if spawned.is_ok() && tx.send(request).is_ok() {
        #[cfg(test)]
        platform::SENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *worker = Some(tx);
    }
}

#[cfg(test)]
pub(crate) fn is_active() -> bool {
    !lock().is_empty()
}

#[cfg(target_os = "android")]
mod platform {
    use crate::telemetry_dashboard::proximity_native::call_class;

    const CLASS: &str = "com.ubseds.gs26.VoiceCallBridge";

    pub(super) fn apply(request: super::Request) {
        let method = match request {
            super::Request::Start => "start",
            super::Request::Stop => "stop",
        };
        let _ = call_class(
            CLASS,
            method,
            "(Landroid/content/Context;)V",
            &[],
            |_, _| Some(()),
        );
    }
}

#[cfg(not(target_os = "android"))]
mod platform {
    /// What the worker carried out, in order (tests).
    #[cfg(test)]
    pub(super) static DONE: std::sync::Mutex<Vec<super::Request>> =
        std::sync::Mutex::new(Vec::new());
    /// Signalled after each request the worker carried out (tests).
    #[cfg(test)]
    pub(super) static APPLIED: std::sync::Condvar = std::sync::Condvar::new();
    /// How many requests were queued for the worker (tests).
    #[cfg(test)]
    pub(super) static SENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    pub(super) fn apply(_request: super::Request) {
        #[cfg(test)]
        {
            DONE.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(_request);
            APPLIED.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_android_runs_a_service() {
        assert!(runs_service("android"));
        for platform in ["ios", "macos", "windows", "linux", "web"] {
            assert!(!runs_service(platform), "{platform}");
        }
    }

    /// The call state is one process static: its tests take turns.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn on(frame: &str) {
        page_message(
            frame,
            &serde_json::json!({"type":"gs26-voice-call","active":true}),
        );
    }

    /// Waits until the worker has carried out every request queued so far
    /// (an earlier test's included) and returns all it carried out. Taken
    /// at a test's start and end, the window holds that test's requests only.
    fn settled() -> Vec<Request> {
        use std::sync::atomic::Ordering;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut done = platform::DONE.lock().unwrap_or_else(|e| e.into_inner());
        while done.len() < platform::SENT.load(Ordering::SeqCst) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero(), "the worker never caught up");
            done = platform::APPLIED
                .wait_timeout(done, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        done.clone()
    }

    /// What the worker carried out since `from` (a `settled` length).
    fn done_after(from: usize) -> Vec<Request> {
        settled()[from..].to_vec()
    }

    #[test]
    fn the_call_follows_the_page_and_ends_on_sign_out() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        signed_out();
        assert!(!is_active());
        on("voice");
        assert!(is_active());
        // Repeats and malformed messages change nothing.
        assert!(!change(|calls| {
            calls.insert("voice".into());
        }));
        page_message(
            "voice",
            &serde_json::json!({"type":"gs26-voice-call","active":"no"}),
        );
        page_message(
            "voice",
            &serde_json::json!({"type":"gs26-intent","active":false}),
        );
        assert!(is_active());
        signed_out();
        assert!(!is_active());
    }

    /// Requests reach the platform in the order of the changes, however
    /// quickly they come: a join and leave never ends with the service up.
    #[test]
    fn starts_and_stops_reach_the_platform_in_order() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        signed_out();
        let from = settled().len();
        for _ in 0..50 {
            on("voice");
            signed_out();
        }
        let done = done_after(from);
        assert_eq!(done.len(), 100);
        for pair in done.chunks(2) {
            assert_eq!(pair, [Request::Start, Request::Stop]);
        }
    }

    /// A refused start is asked again on the way back to the foreground;
    /// nothing is asked with no call on.
    #[test]
    fn a_call_asks_for_its_service_again_when_the_app_resumes() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        signed_out();
        let from = settled().len();
        resumed();
        on("voice");
        resumed();
        signed_out();
        assert_eq!(
            done_after(from),
            [Request::Start, Request::Start, Request::Stop]
        );
    }

    /// Another frame's page saying it is not in a call never ends this one.
    #[test]
    fn calls_are_kept_per_frame() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        signed_out();
        on("gs26-crew-voice");
        page_message(
            "gs26-studio-audio",
            &serde_json::json!({"type":"gs26-voice-call","active":false}),
        );
        assert!(is_active());
        on("gs26-studio-audio");
        frame_gone("gs26-crew-voice");
        assert!(is_active(), "still on while the other frame's call is");
        frame_gone("gs26-studio-audio");
        assert!(!is_active());
    }

    /// The frame whose page holds the call going (unmounted, reloaded, another
    /// station) ends it; another frame going does not.
    #[test]
    fn the_call_ends_with_its_frame() {
        let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        signed_out();
        on("gs26-crew-voice");
        frame_gone("gs26-media");
        assert!(is_active());
        frame_gone("gs26-crew-voice");
        assert!(!is_active());
    }

    /// A relaunch starts nothing: the state is a process static, never stored.
    #[test]
    fn the_call_state_is_never_persisted() {
        let source = include_str!("native_voice_call.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for forbidden in ["native_storage", "std::fs", "localStorage"] {
            assert!(!code.contains(forbidden), "{forbidden}");
        }
    }
}

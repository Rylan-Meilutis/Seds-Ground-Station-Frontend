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

use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether this platform runs a native service for a call in the background.
pub(crate) const fn runs_service(platform: &str) -> bool {
    matches!(platform.as_bytes(), b"android")
}

/// The page's `gs26-voice-call` message; anything else is ignored.
pub(crate) fn page_message(message: &serde_json::Value) {
    if message["type"] != "gs26-voice-call" {
        return;
    }
    if let Some(active) = message["active"].as_bool() {
        set_active(active);
    }
}

/// The dashboard has no signed-in session: no call can be on.
pub(crate) fn signed_out() {
    set_active(false);
}

/// Records the call state and starts or stops the service on a change;
/// returns whether it changed.
pub(crate) fn set_active(active: bool) -> bool {
    if ACTIVE.swap(active, Ordering::SeqCst) == active {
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
    if runs_service(crate::native_voice_audio::platform()) {
        platform::apply(active);
    }
    true
}

#[cfg(test)]
pub(crate) fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

#[cfg(target_os = "android")]
mod platform {
    use crate::telemetry_dashboard::proximity_native::call_class;

    const CLASS: &str = "com.ubseds.gs26.VoiceCallBridge";

    pub(super) fn apply(active: bool) {
        let method = if active { "start" } else { "stop" };
        // Off the UI thread: the bridge calls into the activity and service.
        let _ = std::thread::Builder::new()
            .name("gs26-voice-call".into())
            .spawn(move || {
                let _ = call_class(
                    CLASS,
                    method,
                    "(Landroid/content/Context;)V",
                    &[],
                    |_, _| Some(()),
                );
            });
    }
}

#[cfg(not(target_os = "android"))]
mod platform {
    pub(super) fn apply(_active: bool) {}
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

    #[test]
    fn the_call_follows_the_page_and_ends_on_sign_out() {
        signed_out();
        assert!(!is_active());
        page_message(&serde_json::json!({"type":"gs26-voice-call","active":true}));
        assert!(is_active());
        // Repeats and malformed messages change nothing.
        assert!(!set_active(true));
        page_message(&serde_json::json!({"type":"gs26-voice-call","active":"no"}));
        page_message(&serde_json::json!({"type":"gs26-intent","active":false}));
        assert!(is_active());
        signed_out();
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

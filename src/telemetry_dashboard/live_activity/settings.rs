//! Settings → General: when the lock-screen live status runs (phone apps).
//!
//! The note under the choices appears only when something is missing on
//! this device, and says what. When the status can't run at all (iOS too
//! old, or a build without the Live Activity) the choices are disabled and
//! Off shows as selected; the saved choice is kept for a device or build
//! that can.
use super::native::{self, Availability, Capability, LiveUpdates, Platform, RunPhase, RunStatus};
use super::{LIVE_ACTIVITY_MODE, Mode, set_mode};
use crate::telemetry_dashboard::layout::ThemeConfig;
use dioxus::prelude::*;

/// iOS release that has Live Activities (`ActivityContent`).
const IOS_MIN: (u32, u32) = (16, 2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteKind {
    /// The status can't run here: the choices are disabled.
    Blocking,
    /// Turned off by the user in system settings.
    Warning,
    /// It runs, with less than the full feature.
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    pub kind: NoteKind,
    pub text: String,
}

/// `Some(true)` for iOS 16.2 or later, `None` when the version is unreadable.
fn ios_supported(version: &str) -> Option<bool> {
    let mut parts = version.trim().split('.');
    let major: u32 = parts.next()?.trim().parse().ok()?;
    let minor: u32 = parts.next().map_or(Some(0), |p| p.trim().parse().ok())?;
    Some((major, minor) >= IOS_MIN)
}

fn runs(version: &str, os: &str) -> String {
    if version.trim().is_empty() {
        String::new()
    } else {
        format!(" (this device runs {os} {})", version.trim())
    }
}

/// What, if anything, Settings says about this device.
pub(crate) fn note(cap: &Capability) -> Option<Note> {
    let note = |kind, text: String| Some(Note { kind, text });
    match cap.platform {
        Platform::Ios => {
            let os_ok = ios_supported(&cap.os_version);
            if os_ok == Some(false)
                || (os_ok.is_none() && cap.in_build && cap.availability == Availability::Unsupported)
            {
                return note(
                    NoteKind::Blocking,
                    format!("Needs iOS 16.2 or later{}.", runs(&cap.os_version, "iOS")),
                );
            }
            if !cap.in_build {
                return note(
                    NoteKind::Blocking,
                    "This build doesn't include the Live Activity.".to_string(),
                );
            }
            match cap.availability {
                Availability::Enabled => None,
                Availability::Disabled => note(
                    NoteKind::Warning,
                    "Live Activities are off for this app. Turn them on in iOS Settings to see the status on the lock screen.".to_string(),
                ),
                // The framework loaded on iOS 16.2+ but reports no
                // ActivityKit: treat it as a build without it.
                Availability::Unsupported => note(
                    NoteKind::Blocking,
                    "This build doesn't include the Live Activity.".to_string(),
                ),
            }
        }
        Platform::Android => match (cap.availability, cap.live_updates) {
            (Availability::Disabled | Availability::Unsupported, _) => note(
                NoteKind::Warning,
                "Notifications are off for this app. Allow them in Android Settings to see the status on the lock screen.".to_string(),
            ),
            (_, LiveUpdates::OsTooOld) => note(
                NoteKind::Info,
                format!(
                    "Shows as an ongoing notification. Live Updates (the status-bar chip) need Android 16 or later{}.",
                    runs(&cap.os_version, "Android")
                ),
            ),
            (_, LiveUpdates::TurnedOff) => note(
                NoteKind::Info,
                "Live Updates are off for this app, so it shows as an ongoing notification. Turn them on in Android Settings for the status-bar chip.".to_string(),
            ),
            _ => None,
        },
    }
}

/// What the Live Activity is doing right now (iOS), under the device note:
/// running, waiting for the app to be opened, refused (with iOS's reason) or
/// swiped away. In "During operations" on iOS with nothing running, how
/// that mode starts. `None` when there is nothing to say.
pub(crate) fn run_note(platform: Platform, mode: Mode, run: Option<&RunStatus>) -> Option<Note> {
    if mode == Mode::Off || platform != Platform::Ios {
        return None;
    }
    let note = |kind, text: String| Some(Note { kind, text });
    match run.map(|r| (r.phase, r.reason.as_str())) {
        Some((RunPhase::Showing, _)) => note(NoteKind::Info, "Showing on the lock screen.".into()),
        Some((RunPhase::WaitingForForeground, _)) => note(
            NoteKind::Warning,
            "Waiting to start: iOS starts a Live Activity only while this app is open. It starts the next time you open the app.".into(),
        ),
        Some((RunPhase::Failed, reason)) => note(
            NoteKind::Warning,
            if reason.is_empty() {
                "Live Activity unavailable.".to_string()
            } else {
                format!("Live Activity unavailable: {reason}.")
            },
        ),
        Some((RunPhase::DismissedByUser, _)) => note(
            NoteKind::Info,
            "Removed from the lock screen. It comes back when the operation ends or you connect to a station again.".into(),
        ),
        // The device note already says Live Activities are off.
        Some((RunPhase::TurnedOff, _)) => None,
        Some((RunPhase::Idle, _)) | None => (mode == Mode::Auto).then(|| Note {
            kind: NoteKind::Info,
            text: "Starts when an operation begins while this app is open: iOS can't start it from the background. \"While connected\" has it on the lock screen before the phone is locked.".into(),
        }),
    }
}

/// How often the card re-reads what the Live Activity is doing.
const RUN_REFRESH_MS: u64 = 2_000;

/// Whether Settings shows the card: the phone apps, or a browser test's stand-in.
pub(in crate::telemetry_dashboard) fn card_available() -> bool {
    super::SUPPORTED_PLATFORM || native::capability().is_some()
}

#[component]
pub(in crate::telemetry_dashboard) fn LiveActivitySettingsCard(theme: ThemeConfig) -> Element {
    let saved = *LIVE_ACTIVITY_MODE.read();
    let mut run = use_signal(native::run_status);
    use_future(move || async move {
        loop {
            crate::telemetry_dashboard::sleep_ms(RUN_REFRESH_MS).await;
            let next = native::run_status();
            if *run.peek() != next {
                run.set(next);
            }
        }
    });
    let capability = native::capability();
    let note = capability.as_ref().and_then(note);
    let blocked = note.as_ref().is_some_and(|n| n.kind == NoteKind::Blocking);
    let selected = if blocked { Mode::Off } else { saved };
    let show_note = note
        .as_ref()
        .is_some_and(|n| n.kind == NoteKind::Blocking || selected != Mode::Off);
    let card = format!(
        "padding:16px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:8px;",
        theme.border, theme.panel_background
    );
    let chip = |on: bool| {
        crate::telemetry_dashboard::settings::form_controls::choice_chip_style(&theme, on)
    };
    let note_style = |kind: Option<NoteKind>| match kind {
        Some(NoteKind::Info) => (theme.text_soft.clone(), "info"),
        Some(NoteKind::Warning) => (theme.warning_text.clone(), "warning"),
        _ => (theme.warning_text.clone(), "blocking"),
    };
    let (note_color, note_kind) = note_style(note.as_ref().map(|n| n.kind));
    let run_line = if blocked {
        None
    } else {
        capability
            .as_ref()
            .and_then(|cap| run_note(cap.platform, selected, run.read().as_ref()))
    };
    let (run_color, run_kind) = note_style(run_line.as_ref().map(|n| n.kind));
    rsx! {
        div { style: "{card}", "data-settings-card": "live-activity",
            div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "Lock screen status" }
            div { style: "font-size:13px; color:{theme.text_soft};",
                "Flight state, T-clock, abort and the station's key readings on the lock screen, updated by this app while it runs."
            }
            div { role: "group", "aria-label": "Lock screen status", style: "display:flex; gap:8px; flex-wrap:wrap;",
                for mode in Mode::ALL {
                    button {
                        r#type: "button",
                        aria_pressed: selected == mode,
                        disabled: blocked && mode != Mode::Off,
                        style: chip(selected == mode),
                        onclick: move |_| set_mode(mode),
                        "{mode.label()}"
                    }
                }
            }
            if show_note {
                if let Some(note) = note.as_ref() {
                    div { role: "status", "data-live-status-note": "{note_kind}", style: "font-size:13px; color:{note_color};", "{note.text}" }
                }
            }
            if let Some(line) = run_line.as_ref() {
                div { role: "status", "data-live-status-run": "{run_kind}", style: "font-size:13px; color:{run_color};", "{line.text}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ios(version: &str, in_build: bool, availability: Availability) -> Capability {
        Capability {
            platform: Platform::Ios,
            os_version: version.into(),
            in_build,
            availability,
            live_updates: LiveUpdates::NotApplicable,
        }
    }

    fn android(availability: Availability, live_updates: LiveUpdates) -> Capability {
        Capability {
            platform: Platform::Android,
            os_version: "14".into(),
            in_build: true,
            availability,
            live_updates,
        }
    }

    #[test]
    fn a_supported_iphone_shows_no_note() {
        assert_eq!(note(&ios("26.4", true, Availability::Enabled)), None);
        assert_eq!(note(&ios("16.2", true, Availability::Enabled)), None);
    }

    #[test]
    fn an_old_iphone_says_which_version_it_runs() {
        let n = note(&ios("15.8.3", false, Availability::Unsupported)).unwrap();
        assert_eq!(n.kind, NoteKind::Blocking);
        assert_eq!(
            n.text,
            "Needs iOS 16.2 or later (this device runs iOS 15.8.3)."
        );
        // 16.1 is still too old, whether or not the framework loaded.
        let n = note(&ios("16.1", true, Availability::Unsupported)).unwrap();
        assert_eq!(
            n.text,
            "Needs iOS 16.2 or later (this device runs iOS 16.1)."
        );
    }

    #[test]
    fn a_build_without_the_live_activity_says_so() {
        // The simulator build that prompted this: iOS 26.4, no framework.
        let n = note(&ios("26.4", false, Availability::Unsupported)).unwrap();
        assert_eq!(n.kind, NoteKind::Blocking);
        assert_eq!(n.text, "This build doesn't include the Live Activity.");
    }

    #[test]
    fn turned_off_live_activities_are_a_warning_not_a_block() {
        let n = note(&ios("26.4", true, Availability::Disabled)).unwrap();
        assert_eq!(n.kind, NoteKind::Warning);
    }

    #[test]
    fn android_notes_follow_what_the_bridge_reports() {
        assert_eq!(
            note(&android(Availability::Enabled, LiveUpdates::Available)),
            None
        );
        let off = note(&android(Availability::Disabled, LiveUpdates::Available)).unwrap();
        assert_eq!(off.kind, NoteKind::Warning);
        let old = note(&android(Availability::Enabled, LiveUpdates::OsTooOld)).unwrap();
        assert_eq!(old.kind, NoteKind::Info);
        assert!(
            old.text
                .ends_with("need Android 16 or later (this device runs Android 14)."),
            "{}",
            old.text
        );
        let chip_off = note(&android(Availability::Enabled, LiveUpdates::TurnedOff)).unwrap();
        assert_eq!(chip_off.kind, NoteKind::Info);
    }

    fn run(phase: RunPhase, reason: &str) -> RunStatus {
        RunStatus {
            phase,
            reason: reason.into(),
        }
    }

    #[test]
    fn the_run_line_says_what_the_live_activity_is_doing() {
        let ios = Platform::Ios;
        let line = |mode, status: Option<RunStatus>| run_note(ios, mode, status.as_ref());
        assert_eq!(
            line(Mode::Connected, Some(run(RunPhase::Showing, "")))
                .unwrap()
                .text,
            "Showing on the lock screen."
        );
        let waiting = line(
            Mode::Connected,
            Some(run(RunPhase::WaitingForForeground, "x")),
        )
        .unwrap();
        assert_eq!(waiting.kind, NoteKind::Warning);
        assert!(waiting.text.starts_with(
            "Waiting to start: iOS starts a Live Activity only while this app is open."
        ));
        let failed = line(
            Mode::Connected,
            Some(run(
                RunPhase::Failed,
                "too many Live Activities are running on this iPhone",
            )),
        )
        .unwrap();
        assert_eq!(failed.kind, NoteKind::Warning);
        assert_eq!(
            failed.text,
            "Live Activity unavailable: too many Live Activities are running on this iPhone."
        );
        assert!(
            line(Mode::Connected, Some(run(RunPhase::DismissedByUser, "")))
                .unwrap()
                .text
                .starts_with("Removed from the lock screen.")
        );
        // Turned off is the device note's job; idle while connected says nothing.
        assert_eq!(
            line(Mode::Connected, Some(run(RunPhase::TurnedOff, ""))),
            None
        );
        assert_eq!(line(Mode::Connected, Some(run(RunPhase::Idle, ""))), None);
        assert_eq!(line(Mode::Connected, None), None);
        // "During operations" with nothing running says how it starts on iOS.
        let auto = line(Mode::Auto, Some(run(RunPhase::Idle, ""))).unwrap();
        assert_eq!(auto.kind, NoteKind::Info);
        assert!(auto.text.contains("iOS can't start it from the background"));
        // Off, and Android, say nothing.
        assert_eq!(line(Mode::Off, Some(run(RunPhase::Failed, "x"))), None);
        assert_eq!(
            run_note(
                Platform::Android,
                Mode::Auto,
                Some(&run(RunPhase::Failed, "x"))
            ),
            None
        );
    }

    #[test]
    fn ios_versions_compare_numerically() {
        assert_eq!(ios_supported("16.10"), Some(true));
        assert_eq!(ios_supported("16"), Some(false));
        assert_eq!(ios_supported("17"), Some(true));
        assert_eq!(ios_supported(""), None);
    }
}

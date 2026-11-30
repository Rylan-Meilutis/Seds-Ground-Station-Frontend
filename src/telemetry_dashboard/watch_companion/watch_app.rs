//! The watch app's version and build, reported in the watch's `hello` and
//! `activity` messages, logged when it changes and shown in Settings → Watch
//! next to this phone app's (docs/watch-companion.md "Watch app version").
use serde::Deserialize;
use std::sync::Mutex;

/// Longest version or build string kept from the watch.
const MAX_FIELD: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WatchApp {
    /// `watchos` or `wearos`.
    pub platform: String,
    /// watchOS `CFBundleShortVersionString`, Wear OS `versionName`.
    pub version: String,
    /// watchOS `CFBundleVersion`, Wear OS `versionCode`.
    pub build: String,
}

impl WatchApp {
    fn cleaned(mut self) -> Self {
        for field in [&mut self.platform, &mut self.version, &mut self.build] {
            field.retain(|c| c.is_ascii_graphic() || c == ' ');
            field.truncate(MAX_FIELD);
        }
        self
    }

    /// "Apple Watch app 0.4.0 (43)".
    pub fn label(&self) -> String {
        let name = match self.platform.as_str() {
            "watchos" => "Apple Watch app",
            "wearos" => "Wear OS app",
            _ => "Watch app",
        };
        let version = if self.version.is_empty() {
            "?"
        } else {
            self.version.as_str()
        };
        if self.build.is_empty() {
            format!("{name} {version}")
        } else {
            format!("{name} {version} ({})", self.build)
        }
    }
}

/// How the watch app compares with this phone app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// No version heard from the watch yet (or a build from before versions
    /// were reported).
    Unknown,
    Same,
    /// A different version: both still talk wire format v1, but the watch
    /// may miss features or fixes, so Settings says so.
    Different,
}

/// Same version string; on watchOS (stamped with the iOS app's version and
/// build) also the same build. Wear OS release builds carry the phone's
/// version name and their own version code, so only the name is compared.
pub fn compare(watch: Option<&WatchApp>, phone_version: &str, phone_build: &str) -> Match {
    let Some(watch) = watch.filter(|w| !w.version.is_empty()) else {
        return Match::Unknown;
    };
    let same_build = watch.platform != "watchos" || watch.build == phone_build;
    if watch.version == phone_version && same_build {
        Match::Same
    } else {
        Match::Different
    }
}

/// One Settings line: the watch's version, the phone's and whether they differ.
pub fn status_text(watch: Option<&WatchApp>, phone_version: &str, phone_build: &str) -> String {
    let phone = format!("phone app {phone_version} ({phone_build})");
    match (watch, compare(watch, phone_version, phone_build)) {
        (Some(w), Match::Same) => format!("{} · same as the {phone}", w.label()),
        (Some(w), Match::Different) => format!(
            "{} · {phone}: versions differ; install the watch app that came with this phone build",
            w.label()
        ),
        _ => format!("Watch app version not reported yet (open the GS app on the watch) · {phone}"),
    }
}

static WATCH_APP: Mutex<Option<WatchApp>> = Mutex::new(None);

/// Records the version a watch message reported and logs a change.
pub(crate) fn note(app: Option<WatchApp>) {
    let Some(app) = app.map(WatchApp::cleaned) else {
        return;
    };
    let Ok(mut slot) = WATCH_APP.lock() else {
        return;
    };
    if slot.as_ref() == Some(&app) {
        return;
    }
    let (version, build) = crate::telemetry_dashboard::version_page::app_version_and_build();
    crate::debug_log::append(&format!(
        "[watch] {} · {}",
        app.label(),
        status_text(Some(&app), &version, &build)
    ));
    *slot = Some(app);
}

/// The last version the watch reported.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn current() -> Option<WatchApp> {
    WATCH_APP.lock().ok().and_then(|slot| slot.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(platform: &str, version: &str, build: &str) -> WatchApp {
        WatchApp {
            platform: platform.into(),
            version: version.into(),
            build: build.into(),
        }
    }

    #[test]
    fn versions_compare_per_platform() {
        assert_eq!(compare(None, "0.4.0", "43"), Match::Unknown);
        assert_eq!(
            compare(Some(&app("watchos", "", "")), "0.4.0", "43"),
            Match::Unknown
        );
        assert_eq!(
            compare(Some(&app("watchos", "0.4.0", "43")), "0.4.0", "43"),
            Match::Same
        );
        assert_eq!(
            compare(Some(&app("watchos", "0.4.0", "42")), "0.4.0", "43"),
            Match::Different
        );
        // An unstamped simulator build keeps the watch project's 1.0 (1).
        assert_eq!(
            compare(Some(&app("watchos", "1.0", "1")), "0.4.0", "43"),
            Match::Different
        );
        // Wear OS: own version code, the phone's version name.
        assert_eq!(
            compare(Some(&app("wearos", "0.4.0", "1000000043")), "0.4.0", "43"),
            Match::Same
        );
        assert_eq!(
            compare(Some(&app("wearos", "1.0", "1")), "0.4.0", "43"),
            Match::Different
        );
    }

    #[test]
    fn status_lines_name_both_versions() {
        assert_eq!(
            status_text(Some(&app("watchos", "0.4.0", "43")), "0.4.0", "43"),
            "Apple Watch app 0.4.0 (43) · same as the phone app 0.4.0 (43)"
        );
        assert_eq!(
            status_text(Some(&app("wearos", "1.0", "1")), "0.4.0", "43"),
            "Wear OS app 1.0 (1) · phone app 0.4.0 (43): versions differ; install the watch app that came with this phone build"
        );
        assert!(status_text(None, "0.4.0", "43").starts_with("Watch app version not reported yet"));
    }

    #[test]
    fn reported_fields_are_bounded_and_printable() {
        let dirty = app("watchos\n", &"9".repeat(100), "4\u{7}3").cleaned();
        assert_eq!(dirty.platform, "watchos");
        assert_eq!(dirty.version.len(), MAX_FIELD);
        assert_eq!(dirty.build, "43");
    }
}

//! Location diagnostics for the app's log (frontend.log, exported from
//! Settings): where this device's position comes from and when it stops.
//!
//! - iOS: the dashboard's CoreLocation session (assets/LocationShim.m, the
//!   map's fix) and the proximity shim (assets/ProximityShim.m) are read
//!   every few seconds and their changes logged: authorization, precise or
//!   approximate location, updates started or stopped, the first fix,
//!   CLLocationManager errors.
//! - Android: LocationShim.kt and ProximityService.kt report events by code
//!   ([`android_location_event`]).
//! - Every platform: which source a consumer used (the map, the proximity
//!   lock), a stale fix a consumer read, and the proximity reporter's
//!   background location decisions with their reason.
//!
//! Lines are `[location] …`; successes once per session, changes and
//! failures rate-limited (`debug_log::event`). No coordinates are logged.
use crate::debug_log::{Every, event};
use dioxus::prelude::*;

const TAG: &str = "location";
/// A flapping state or a repeated failure: at most one line a minute per kind.
const FAILURE_EVERY: Every = Every::Ms(60_000);

/// What the iOS location managers report (see the shims' exports).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) struct NativeState {
    /// CLAuthorizationStatus of the dashboard session; -999 before it asked.
    pub auth: i32,
    /// 0 full (precise), 1 reduced (approximate), -1 unknown.
    pub accuracy: i32,
    pub started: bool,
    pub fix_seen: bool,
    /// Last CLLocationManager error code, -1 none.
    pub error: i32,
    /// The proximity shim: authorization, state (0 off, 1 running, 2 waiting
    /// for the user to open the app, 3 not authorised), last error (-1 none).
    pub proximity_auth: i32,
    pub proximity_state: i32,
    pub proximity_error: i32,
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn auth_name(code: i32) -> &'static str {
    match code {
        0 => "not determined",
        1 => "restricted",
        2 => "denied",
        3 => "always",
        4 => "while in use",
        5 => "location services off",
        _ => "not asked yet",
    }
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn cl_error_name(code: i32) -> String {
    let name = match code {
        0 => "location unknown",
        1 => "denied",
        2 => "network",
        3 => "heading failure",
        _ => "error",
    };
    format!("{name} (kCLError {code})")
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn proximity_state_name(code: i32) -> &'static str {
    match code {
        1 => "running",
        2 => "waiting for the user to open the app (background launch)",
        3 => "asked to start but not authorised",
        _ => "off",
    }
}

/// The lines (key, rate, text) for a change of the native state.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn native_changes(
    prev: Option<&NativeState>,
    next: &NativeState,
    fix_age_s: Option<f64>,
) -> Vec<(String, Every, String)> {
    let mut out = Vec::new();
    let changed = |f: fn(&NativeState) -> i32| prev.is_none_or(|p| f(p) != f(next));
    if changed(|s| s.auth) {
        out.push((
            format!("auth:{}", next.auth),
            FAILURE_EVERY,
            format!("dashboard location authorization: {}", auth_name(next.auth)),
        ));
    }
    if next.accuracy >= 0 && changed(|s| s.accuracy) {
        out.push((
            format!("accuracy:{}", next.accuracy),
            FAILURE_EVERY,
            format!(
                "location accuracy authorization: {}",
                if next.accuracy == 0 {
                    "precise"
                } else {
                    "approximate (reduced)"
                }
            ),
        ));
    }
    if changed(|s| s.started as i32) {
        out.push((
            format!("started:{}", next.started),
            FAILURE_EVERY,
            if next.started {
                "dashboard location updates started (foreground)".into()
            } else {
                "dashboard location updates not running".into()
            },
        ));
    }
    if next.fix_seen && prev.is_none_or(|p| !p.fix_seen) {
        let age = fix_age_s
            .filter(|a| a.is_finite())
            .map(|a| format!(", {a:.0} s old"))
            .unwrap_or_default();
        out.push((
            "first-fix".into(),
            Every::Once,
            format!("dashboard location: first fix{age}"),
        ));
    }
    if next.error >= 0 && changed(|s| s.error) {
        out.push((
            format!("error:{}", next.error),
            FAILURE_EVERY,
            format!("dashboard location error: {}", cl_error_name(next.error)),
        ));
    }
    if changed(|s| s.proximity_auth) {
        out.push((
            format!("prox-auth:{}", next.proximity_auth),
            FAILURE_EVERY,
            format!(
                "proximity location authorization: {}",
                auth_name(next.proximity_auth)
            ),
        ));
    }
    if changed(|s| s.proximity_state) {
        out.push((
            format!("prox-state:{}", next.proximity_state),
            FAILURE_EVERY,
            format!(
                "proximity location: {}",
                proximity_state_name(next.proximity_state)
            ),
        ));
    }
    if next.proximity_error >= 0 && changed(|s| s.proximity_error) {
        out.push((
            format!("prox-error:{}", next.proximity_error),
            FAILURE_EVERY,
            format!(
                "proximity location error: {}",
                cl_error_name(next.proximity_error)
            ),
        ));
    }
    out
}

/// The text of an Android location event (LocationShim.kt `EVENT_*`).
pub(crate) fn android_location_event(code: i32, value: i32) -> Option<(String, String)> {
    let providers = |v: i32| match (v & 1 != 0, v & 2 != 0) {
        (true, true) => "GPS and network",
        (true, false) => "GPS",
        (false, true) => "network",
        _ => "no provider",
    };
    let text = match code {
        1 => format!("dashboard location updates started ({})", providers(value)),
        2 => "dashboard location updates stopped".into(),
        3 => format!(
            "location permission missing{}",
            if value == 1 {
                " (already asked)"
            } else {
                "; asking"
            }
        ),
        4 => format!(
            "location permission refused by Android ({})",
            providers(value)
        ),
        5 => format!("location provider off: {}", providers(value)),
        6 => format!("location provider on: {}", providers(value)),
        7 => "proximity fused location started".into(),
        8 => "proximity fused location stopped".into(),
        9 => format!(
            "proximity fused location failed{}",
            if value == 1 { " (permission)" } else { "" }
        ),
        _ => return None,
    };
    Some((format!("android:{code}:{value}"), text))
}

/// Logs an Android location event (called from gps_android.rs's JNI entry).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn log_android_event(code: i32, value: i32) {
    if let Some((key, text)) = android_location_event(code, value) {
        let every = if matches!(code, 1 | 7) {
            Every::Ms(300_000)
        } else {
            FAILURE_EVERY
        };
        event(TAG, &key, every, &text);
    }
}

/// A consumer (the map, the proximity lock) used this source: logged when
/// it changes, once per source per five minutes.
pub(crate) fn note_source(consumer: &str, source: &str, available: bool) {
    let state = if available {
        "has a position"
    } else {
        "has no position yet"
    };
    event(
        TAG,
        &format!("source:{consumer}:{source}:{available}"),
        Every::Ms(300_000),
        &format!("{consumer}: {source} {state}"),
    );
}

/// A consumer read a fix too old to use.
pub(crate) fn note_stale(consumer: &str, source: &str, age_ms: i64) {
    event(
        TAG,
        &format!("stale:{consumer}"),
        Every::Ms(300_000),
        &format!(
            "{consumer}: {source} fix is {} s old, too old to use",
            age_ms / 1000
        ),
    );
}

/// The proximity reporter turned background location on or off, and why.
pub(crate) fn note_background(on: bool, reason: &str) {
    event(
        TAG,
        &format!("background:{on}:{reason}"),
        FAILURE_EVERY,
        &format!(
            "proximity background location {}: {reason}",
            if on { "on" } else { "off" }
        ),
    );
}

#[cfg(target_os = "ios")]
mod ios {
    use super::NativeState;
    unsafe extern "C" {
        fn gs26_location_auth_status() -> i32;
        fn gs26_location_started() -> i32;
        fn gs26_location_callback_seen() -> i32;
        fn gs26_last_location_error_code() -> i32;
        fn gs26_location_accuracy_authorization() -> i32;
        fn gs26_last_location_unix_s() -> f64;
        fn gs26_proximity_auth_status() -> i32;
        fn gs26_proximity_state() -> i32;
        fn gs26_proximity_last_error_code() -> i32;
    }
    pub(super) fn read() -> (NativeState, Option<f64>) {
        unsafe {
            let state = NativeState {
                auth: gs26_location_auth_status(),
                accuracy: gs26_location_accuracy_authorization(),
                started: gs26_location_started() != 0,
                fix_seen: gs26_location_callback_seen() != 0,
                error: gs26_last_location_error_code(),
                proximity_auth: gs26_proximity_auth_status(),
                proximity_state: gs26_proximity_state(),
                proximity_error: gs26_proximity_last_error_code(),
            };
            let at = gs26_last_location_unix_s();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(f64::NAN);
            (state, at.is_finite().then(|| now - at))
        }
    }
}

/// Watches the native location managers (iOS) and logs their changes.
/// Mounted with the proximity runtime, for the dashboard's lifetime.
#[component]
pub(crate) fn LocationDiagnostics() -> Element {
    #[cfg(target_os = "ios")]
    use_future(move || async move {
        let mut prev: Option<NativeState> = None;
        loop {
            let (next, age) = ios::read();
            for (key, every, text) in native_changes(prev.as_ref(), &next, age) {
                event(TAG, &key, every, &text);
            }
            prev = Some(next);
            crate::telemetry_dashboard::clock::sleep_ms(2_000).await;
        }
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> NativeState {
        NativeState {
            auth: 4,
            accuracy: 0,
            started: true,
            fix_seen: false,
            error: -1,
            proximity_auth: 4,
            proximity_state: 0,
            proximity_error: -1,
        }
    }

    #[test]
    fn each_native_change_is_one_line() {
        let first = native_changes(None, &state(), None);
        let texts: Vec<&str> = first.iter().map(|(_, _, t)| t.as_str()).collect();
        assert_eq!(
            texts,
            [
                "dashboard location authorization: while in use",
                "location accuracy authorization: precise",
                "dashboard location updates started (foreground)",
                "proximity location authorization: while in use",
                "proximity location: off",
            ]
        );
        assert!(
            native_changes(Some(&state()), &state(), None).is_empty(),
            "no change, no line"
        );
        let fixed = NativeState {
            fix_seen: true,
            ..state()
        };
        let lines = native_changes(Some(&state()), &fixed, Some(3.2));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].1, Every::Once);
        assert_eq!(lines[0].2, "dashboard location: first fix, 3 s old");
        let failed = NativeState {
            error: 1,
            accuracy: 1,
            proximity_state: 2,
            ..fixed
        };
        let texts: Vec<String> = native_changes(Some(&fixed), &failed, None)
            .into_iter()
            .map(|l| l.2)
            .collect();
        assert_eq!(
            texts,
            [
                "location accuracy authorization: approximate (reduced)",
                "dashboard location error: denied (kCLError 1)",
                "proximity location: waiting for the user to open the app (background launch)",
            ]
        );
    }

    #[test]
    fn android_events_have_text_and_unknown_codes_none() {
        assert_eq!(
            android_location_event(1, 3).unwrap().1,
            "dashboard location updates started (GPS and network)"
        );
        assert_eq!(
            android_location_event(5, 1).unwrap().1,
            "location provider off: GPS"
        );
        assert_eq!(
            android_location_event(9, 1).unwrap().1,
            "proximity fused location failed (permission)"
        );
        assert_eq!(android_location_event(42, 0), None);
        // Every code LocationShim.kt sends has a line.
        let kotlin =
            include_str!("../../../platform/android/kotlin/com/ubseds/gs26/LocationShim.kt");
        for code in 1..=9 {
            assert!(
                kotlin.contains(&format!("= {code}\n")),
                "EVENT code {code} defined in LocationShim.kt"
            );
            assert!(android_location_event(code, 0).is_some());
        }
    }
}

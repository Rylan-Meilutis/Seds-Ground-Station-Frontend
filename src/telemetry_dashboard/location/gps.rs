#![allow(dead_code)]

use dioxus::prelude::*;
use dioxus_signals::Signal;

const NATIVE_ALTITUDE_SYNC_MS: u64 = 250;

#[path = "location_failure.rs"]
mod location_failure;
pub use location_failure::LocationFailure;

/// One operating-system location reading for an explicit operator request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceFix {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: Option<f64>,
    pub accuracy_m: Option<f64>,
}

impl DeviceFix {
    /// Rejects non-finite, out-of-range and null-island (0, 0) readings.
    pub fn checked(self) -> Option<Self> {
        let usable = crate::geo_position::valid_lat_lon(self.latitude, self.longitude);
        usable.then_some(Self {
            // GeoClue reports an unknown altitude as -DBL_MAX.
            altitude_m: self
                .altitude_m
                .filter(|v| v.is_finite() && (-15_000.0..=100_000.0).contains(v)),
            accuracy_m: self.accuracy_m.filter(|v| v.is_finite() && *v >= 0.0),
            ..self
        })
    }
}

/// Asks the operating system for one fresh location, used where the desktop or
/// iOS WebView does not grant page geolocation. Web and Android builds use the
/// WebView's `getCurrentPosition` instead. No watch is left running afterwards
/// beyond whatever the dashboard's own GPS driver already runs.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub async fn one_shot_location(timeout: std::time::Duration) -> Result<DeviceFix, String> {
    #[cfg(target_os = "linux")]
    {
        crate::telemetry_dashboard::gps_linux::one_shot(timeout).await
    }
    #[cfg(target_os = "windows")]
    {
        crate::telemetry_dashboard::gps_windows::one_shot(timeout).await
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        crate::telemetry_dashboard::gps_apple::one_shot(timeout).await
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    )))]
    {
        let _ = timeout;
        Err(LocationFailure::Unsupported.message().into())
    }
}

/// Imperative start (only meaningful on platforms that need it).
/// Safe to call multiple times.
pub fn start_gps_updates(_user_gps: Signal<Option<(f64, f64)>>) {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    imp::start(_user_gps);
}

/// Imperative stop (only meaningful on platforms that need it).
pub fn stop_gps_updates() {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    imp::stop();
}

/// Speed and course of the device's latest fix, for the map's smoothing
/// (docs/native-map-and-gse.md "Location modes"). A `None` field: the
/// operating system gave none with that fix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceMotion {
    pub speed_mps: Option<f64>,
    /// True course, degrees clockwise from north, 0..360.
    pub course_deg: Option<f64>,
    pub accuracy_m: Option<f64>,
    /// When the fix was measured (wall clock, ms).
    pub at_ms: i64,
}

impl DeviceMotion {
    /// From the native layers' raw values (NaN or negative: not known).
    pub fn from_raw(speed_mps: f64, course_deg: f64, accuracy_m: f64, at_ms: i64) -> Option<Self> {
        let known = |v: f64| v.is_finite() && v >= 0.0;
        (at_ms > 0).then(|| Self {
            speed_mps: known(speed_mps).then_some(speed_mps),
            course_deg: known(course_deg).then(|| course_deg.rem_euclid(360.0)),
            accuracy_m: known(accuracy_m).then_some(accuracy_m),
            at_ms,
        })
    }
}

/// The latest native fix's motion (iOS, macOS, Android); `None` elsewhere
/// (the web map reads `GeolocationPosition.coords` itself) or before a fix.
pub fn latest_device_motion() -> Option<DeviceMotion> {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    return crate::telemetry_dashboard::gps_apple::latest_motion();
    #[cfg(target_os = "android")]
    return crate::telemetry_dashboard::gps_android::latest_motion();
    #[cfg(not(any(target_os = "ios", target_os = "macos", target_os = "android")))]
    None
}

/// When this app session started (wall clock, ms), on its first use: a fix
/// measured before it is a previous session's cached position (CoreLocation's
/// `location`, Android's last-known location), never the viewer's own fix
/// (docs/native-map-and-gse.md "No fix, no dot").
static SESSION_START_MS: std::sync::OnceLock<i64> = std::sync::OnceLock::new();

/// Clock slack for a fix measured just before the session's first use (a GPS
/// time a little behind the system clock).
pub const SESSION_FIX_SLACK_MS: i64 = 5_000;

fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn session_start_ms() -> i64 {
    *SESSION_START_MS.get_or_init(now_unix_ms)
}

/// Whether a fix measured at `fix_at_ms` belongs to the session that started
/// at `session_start_ms`. A fix with no time is no fix of this session.
pub fn fix_of_this_session(fix_at_ms: i64, session_start_ms: i64) -> bool {
    fix_at_ms > 0 && fix_at_ms >= session_start_ms - SESSION_FIX_SLACK_MS
}

/// What the native location poll writes to the viewer's position signal:
/// `Some(value)` to write, `None` to leave it. `source` is the platform's fix
/// of this session (none before one, or once the source went away: permission
/// revoked); `last_written` what the poll last took from it. A new fix is
/// written; a held fix stays (a viewer standing still keeps it); a source that
/// went away clears the position it put there, never a manual one typed since.
pub fn native_position_update(
    current: Option<(f64, f64)>,
    last_written: Option<(f64, f64)>,
    source: Option<(f64, f64)>,
) -> Option<Option<(f64, f64)>> {
    match source {
        Some(fix) if current != Some(fix) && last_written != Some(fix) => Some(Some(fix)),
        Some(_) => None,
        None if last_written.is_some() && current == last_written => Some(None),
        None => None,
    }
}

/// Location views on screen (the map tab, which also holds the recovery
/// search sheet). The native location runs its faster modes and the heading
/// only while one is (docs/native-map-and-gse.md "Location modes").
static LOCATION_VIEWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Marks a location view on screen while the calling component is mounted.
pub fn use_location_view() {
    use std::sync::atomic::Ordering;
    use_hook(|| {
        if LOCATION_VIEWS.fetch_add(1, Ordering::SeqCst) == 0 {
            set_view_active(true);
        }
    });
    use_drop(|| {
        if LOCATION_VIEWS.fetch_sub(1, Ordering::SeqCst) == 1 {
            set_view_active(false);
        }
    });
}

/// Whether a location view is on screen now.
pub fn location_view_active() -> bool {
    LOCATION_VIEWS.load(std::sync::atomic::Ordering::SeqCst) > 0
}

fn set_view_active(active: bool) {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    imp::set_view_active(active);
    let _ = active;
}

/// ONE common interface:
/// Mount this once in the dashboard and it will:
/// - connect `user_gps`
/// - start/stop native backends if needed
/// - use dioxus_sdk_geolocation on wasm
///
/// This component renders nothing visible.
#[component]
pub fn GpsDriver(
    user_gps: Signal<Option<(f64, f64)>>,
    #[props(optional)] user_altitude_m: Option<Signal<Option<f64>>>,
    #[props(optional)] js_ready: Option<bool>,
) -> Element {
    // wasm: hook-based SDK (no globals, no stop needed)
    #[cfg(target_arch = "wasm32")]
    {
        use dioxus_sdk_geolocation::use_geolocation;

        if let Some(false) = js_ready {
            return rsx!(div {});
        }

        let geo = use_geolocation();

        use_effect(move || {
            if let Ok(pos) = geo() {
                let lat = pos.latitude;
                let lon = pos.longitude;
                // No fix is no position: never a (0, 0) placeholder.
                if crate::geo_position::valid_lat_lon(lat, lon) {
                    user_gps.set(Some((lat, lon)));
                }
                let _ = user_altitude_m;
            } else {
                // not supported / permission denied / unavailable / etc.
                // ignore (or log if you want)
            }
        });

        return rsx!(div {});
    }

    #[cfg(target_os = "windows")]
    {
        use_effect(move || {
            spawn(async move {
                if let Some(user_altitude_m) = user_altitude_m {
                    crate::telemetry_dashboard::gps_windows::run(user_gps, user_altitude_m).await;
                }
            });
        });
        use_drop(|| {
            crate::telemetry_dashboard::gps_windows::stop();
        });

        return rsx!(div {});
    }

    #[cfg(target_os = "linux")]
    {
        use_effect(move || {
            spawn(async move {
                if let Some(user_altitude_m) = user_altitude_m {
                    crate::telemetry_dashboard::gps_linux::run(user_gps, user_altitude_m).await;
                }
            });
        });
        use_drop(|| {
            crate::telemetry_dashboard::gps_linux::stop();
        });

        return rsx!(div {});
    }

    // native imperative backends: start on mount, stop on unmount
    #[cfg(not(any(target_arch = "wasm32", target_os = "windows", target_os = "linux")))]
    {
        use_effect({
            let user_gps = user_gps;
            move || {
                start_gps_updates(user_gps);
                // The native side starts at the full rate until told.
                set_view_active(location_view_active());
                #[cfg(target_os = "ios")]
                if let Some(mut alt_signal) = user_altitude_m {
                    alt_signal.set(crate::telemetry_dashboard::gps_apple::latest_altitude_m());
                }
                #[cfg(target_os = "android")]
                if let Some(mut alt_signal) = user_altitude_m {
                    alt_signal.set(crate::telemetry_dashboard::gps_android::latest_altitude_m());
                }
            }
        });

        #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
        use_effect(move || {
            let _ = session_start_ms();
            let mut user_gps = user_gps;
            spawn(async move {
                // The source's fix of this session, or none once it went away
                // (docs/native-map-and-gse.md "No fix, no dot").
                let mut last_written: Option<(f64, f64)> = None;
                loop {
                    #[cfg(target_os = "android")]
                    let source = crate::telemetry_dashboard::gps_android::session_location();
                    #[cfg(any(target_os = "ios", target_os = "macos"))]
                    let source = crate::telemetry_dashboard::gps_apple::session_location();
                    let current = *user_gps.peek();
                    if let Some(next) = native_position_update(current, last_written, source) {
                        user_gps.set(next);
                    }
                    last_written = source;

                    #[cfg(any(target_os = "ios", target_os = "macos"))]
                    if let Some(mut alt_signal) = user_altitude_m {
                        alt_signal.set(crate::telemetry_dashboard::gps_apple::latest_altitude_m());
                    }

                    #[cfg(target_os = "android")]
                    if let Some(mut alt_signal) = user_altitude_m {
                        alt_signal
                            .set(crate::telemetry_dashboard::gps_android::latest_altitude_m());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(NATIVE_ALTITUDE_SYNC_MS))
                        .await;
                }
            });
        });

        // Stop when this component is dropped (unmounted)
        use_drop(|| {
            stop_gps_updates();
        });

        rsx!(div {})
    }
}

//
// Platform-specific imperative backends
//

// Apple platforms
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod imp {
    use super::*;

    pub fn start(user_gps: Signal<Option<(f64, f64)>>) {
        crate::telemetry_dashboard::gps_apple::start(user_gps);
    }

    pub fn stop() {
        crate::telemetry_dashboard::gps_apple::stop();
    }

    pub fn set_view_active(active: bool) {
        crate::telemetry_dashboard::gps_apple::set_view_active(active);
    }
}

// Android
#[cfg(target_os = "android")]
mod imp {
    use super::*;

    pub fn start(_user_gps: Signal<Option<(f64, f64)>>) {
        crate::telemetry_dashboard::gps_android::start();
    }

    pub fn stop() {
        crate::telemetry_dashboard::gps_android::stop();
    }

    pub fn set_view_active(active: bool) {
        crate::telemetry_dashboard::gps_android::set_view_active(active);
    }
}

// Everything else native: no-op
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "android",
    target_arch = "wasm32",
    target_os = "windows",
    target_os = "linux"
)))]
mod imp {
    use dioxus_signals::Signal;

    pub fn start(_user_gps: Signal<Option<(f64, f64)>>) {}
    pub fn stop() {}
}

#[cfg(test)]
mod tests {
    use super::{DeviceFix, DeviceMotion, fix_of_this_session, native_position_update};

    const COOKE: (f64, f64) = (42.9999829, -78.7915133);
    const FURNAS: (f64, f64) = (43.00193, -78.78707);

    #[test]
    fn a_previous_sessions_cached_fix_is_no_fix() {
        let start = 1_800_000_000_000;
        // CoreLocation's `location` / Android's last-known location from
        // yesterday, or from a minute before the app started.
        assert!(!fix_of_this_session(start - 86_400_000, start));
        assert!(!fix_of_this_session(start - 60_000, start));
        assert!(!fix_of_this_session(0, start), "no time, no fix");
        // A fix of this session, a GPS clock a little behind included.
        assert!(fix_of_this_session(start + 1, start));
        assert!(fix_of_this_session(start - 2_000, start));
    }

    #[test]
    fn restart_without_a_fix_draws_no_dot() {
        // A fresh session: the signal starts empty and the source has no fix
        // of this session (the cached one was dropped), so nothing is written.
        assert_eq!(native_position_update(None, None, None), None);
    }

    #[test]
    fn fix_then_unavailable_clears_the_dot_and_a_held_fix_stays() {
        let first = native_position_update(None, None, Some(COOKE));
        assert_eq!(first, Some(Some(COOKE)));
        // Standing still: the same fix every poll, nothing rewritten, never aged out.
        assert_eq!(
            native_position_update(Some(COOKE), Some(COOKE), Some(COOKE)),
            None
        );
        // Walking: the new fix.
        assert_eq!(
            native_position_update(Some(COOKE), Some(COOKE), Some(FURNAS)),
            Some(Some(FURNAS))
        );
        // Permission revoked: the source has no fix, the dot goes.
        assert_eq!(
            native_position_update(Some(FURNAS), Some(FURNAS), None),
            Some(None)
        );
        // Then nothing more to do.
        assert_eq!(native_position_update(None, None, None), None);
        // The iOS callback wrote the fix first: the poll leaves it.
        assert_eq!(native_position_update(Some(COOKE), None, Some(COOKE)), None);
    }

    #[test]
    fn a_manual_position_is_never_cleared_by_the_source() {
        let manual = (43.1, -78.7);
        assert_eq!(
            native_position_update(Some(manual), Some(COOKE), None),
            None
        );
        assert_eq!(native_position_update(Some(manual), None, None), None);
    }

    #[test]
    fn motion_keeps_only_what_the_system_gave() {
        let m = DeviceMotion::from_raw(1.4, 370.0, 6.0, 1_000).unwrap();
        assert_eq!(
            (m.speed_mps, m.accuracy_m, m.at_ms),
            (Some(1.4), Some(6.0), 1_000)
        );
        assert!((m.course_deg.unwrap() - 10.0).abs() < 1e-9);
        let unknown = DeviceMotion::from_raw(f64::NAN, -1.0, f64::INFINITY, 5).unwrap();
        assert_eq!(
            (unknown.speed_mps, unknown.course_deg, unknown.accuracy_m),
            (None, None, None)
        );
        assert_eq!(DeviceMotion::from_raw(1.0, 1.0, 1.0, 0), None);
    }

    #[test]
    fn one_shot_fix_rejects_impossible_readings_and_drops_unknown_fields() {
        let fix = DeviceFix {
            latitude: 43.0,
            longitude: -78.8,
            altitude_m: Some(-f64::MAX),
            accuracy_m: Some(-1.0),
        };
        let checked = fix.checked().unwrap();
        assert_eq!((checked.altitude_m, checked.accuracy_m), (None, None));
        let good = DeviceFix {
            altitude_m: Some(190.0),
            accuracy_m: Some(8.0),
            ..fix
        };
        assert_eq!(good.checked(), Some(good));
        for (lat, lon) in [(0.0, 0.0), (91.0, 0.0), (0.5, 181.0), (f64::NAN, 1.0)] {
            assert!(
                DeviceFix {
                    latitude: lat,
                    longitude: lon,
                    ..fix
                }
                .checked()
                .is_none()
            );
        }
    }
}

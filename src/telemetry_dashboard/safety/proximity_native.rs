//! Platform glue for the proximity lock (docs/proximity-lock.md).
//!
//! * iOS: `assets/ProximityShim.m`: its own CLLocationManager with "Always"
//!   (or "When In Use") authorization and standard location updates that
//!   continue in the background while participating. The fix used is the
//!   newer of the shim's and the dashboard's own (the map's), so the device
//!   can tell in the foreground even while the shim is off. Nothing that relaunches
//!   a closed app: no significant-change, region or visit monitoring.
//! * Android: `ProximityBridge` / `ProximityService` (Kotlin): a foreground
//!   service of type `location` that keeps this process (and so this
//!   reporter) alive in the background and feeds fused location updates into
//!   the same fix the map uses. It stops with the task (swiped away) and is
//!   never restarted; no geofence, alarm or boot receiver.
//!
//! Background work runs only while the app runs: once the user closes it
//! (swipes it away), nothing relaunches it and reporting stops; the
//! station's stale policy and override cover that device
//! (docs/proximity-lock.md, "In the background").
//! * macOS, Windows, Linux: the dashboard's own location, foreground only.
//! * Web: the browser's Geolocation API while the page is open (see
//!   `proximity_lock_view`), foreground only.
//!
//! Coordinates handed to the native layers (the reference point and the
//! device's fix) stay on the device: the native code never sends them.
#![allow(dead_code)]

use super::proximity_lock::{OwnFix, Permission};

/// The pad and the lockout radius (plus exit margin), handed to the native
/// layer only to choose location accuracy (coarse far from the pad, fine
/// near it). It is never registered with the OS as a region or geofence:
/// those relaunch a closed app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fence {
    pub lat: f64,
    pub lon: f64,
    pub radius_m: f64,
}

impl Fence {
    /// The same fence, give or take `tolerance_m` of movement.
    pub(crate) fn close_to(&self, other: &Fence, tolerance_m: f64) -> bool {
        let d = super::watch_companion::geodesy::distance_m(
            super::watch_companion::geodesy::LatLon::new(self.lat, self.lon),
            super::watch_companion::geodesy::LatLon::new(other.lat, other.lon),
        );
        d.is_some_and(|d| d <= tolerance_m) && (self.radius_m - other.radius_m).abs() < 1.0
    }
}

/// What the native layer keeps running for the reporter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Background {
    Off,
    /// Location updates (which also keep the app, and so the reporter,
    /// running in the background while it is not closed), with the pad for
    /// the accuracy choice when there is one. Location runs without a
    /// reference too: otherwise the app is suspended in the background, has
    /// no fix when a reference appears, and the station sees it as "cannot
    /// tell" or silent.
    Location(Option<Fence>),
}

impl Background {
    /// The same request, give or take `tolerance_m` of fence movement.
    pub(crate) fn same_as(&self, other: &Background, tolerance_m: f64) -> bool {
        match (self, other) {
            (Background::Off, Background::Off) => true,
            (Background::Location(None), Background::Location(None)) => true,
            (Background::Location(Some(a)), Background::Location(Some(b))) => {
                a.close_to(b, tolerance_m)
            }
            _ => false,
        }
    }
}

#[cfg(target_os = "ios")]
mod imp {
    use super::*;
    use std::ffi::c_int;
    unsafe extern "C" {
        fn gs26_proximity_auth_status() -> c_int;
        fn gs26_proximity_request(always: c_int);
        fn gs26_proximity_start(lat: f64, lon: f64, radius_m: f64);
        fn gs26_proximity_stop();
        fn gs26_proximity_last_fix(
            lat: *mut f64,
            lon: *mut f64,
            accuracy_m: *mut f64,
            unix_s: *mut f64,
        ) -> c_int;
        fn gs26_proximity_open_settings();
    }
    /// CLAuthorizationStatus: 0 not determined, 1 restricted, 2 denied,
    /// 3 always, 4 when in use. 5: location services off.
    pub fn permission() -> Permission {
        match unsafe { gs26_proximity_auth_status() } {
            0 => Permission::NotDetermined,
            1 | 2 | 5 => Permission::Denied,
            3 => Permission::Background,
            4 => Permission::Foreground,
            _ => Permission::NotDetermined,
        }
    }
    pub fn request_permission(background: bool) {
        unsafe { gs26_proximity_request(background as c_int) }
    }
    /// The newer of the shim's fix and the dashboard's own CoreLocation fix
    /// (the one the map draws): the shim runs only while the reporter asks for
    /// background location, so in the foreground the dashboard's fix may be
    /// the only one. Both are judged by the same freshness rule.
    pub fn own_fix() -> Option<OwnFix> {
        own_fix_with_source().map(|(fix, _)| fix)
    }

    /// The fix and which session gave it (for the app's log).
    pub fn own_fix_with_source() -> Option<(OwnFix, &'static str)> {
        let (shim, dashboard) = (shim_fix(), dashboard_fix());
        let fix = super::super::proximity_lock::newest_fix(shim, dashboard)?;
        Some((
            fix,
            if Some(fix) == shim {
                "proximity CoreLocation session"
            } else {
                "dashboard CoreLocation session (the map's)"
            },
        ))
    }

    fn shim_fix() -> Option<OwnFix> {
        let (mut lat, mut lon, mut acc, mut at) = (f64::NAN, f64::NAN, f64::NAN, f64::NAN);
        if unsafe { gs26_proximity_last_fix(&mut lat, &mut lon, &mut acc, &mut at) } == 0 {
            return None;
        }
        (crate::geo_position::valid_lat_lon(lat, lon) && at.is_finite()).then(|| OwnFix {
            lat,
            lon,
            accuracy_m: acc.is_finite().then_some(acc).filter(|a| *a >= 0.0),
            at_ms: (at * 1000.0) as i64,
        })
    }

    fn dashboard_fix() -> Option<OwnFix> {
        let (lat, lon, accuracy_m, unix_s) = crate::telemetry_dashboard::gps_apple::latest_fix()?;
        unix_s.is_finite().then(|| OwnFix {
            lat,
            lon,
            accuracy_m,
            at_ms: (unix_s * 1000.0) as i64,
        })
    }
    pub fn set_background(want: Background) {
        match want {
            // NaN centre: no pad, accuracy stays fine (ProximityShim.m).
            Background::Location(fence) => {
                let f = fence.unwrap_or(Fence {
                    lat: f64::NAN,
                    lon: f64::NAN,
                    radius_m: 0.0,
                });
                unsafe { gs26_proximity_start(f.lat, f.lon, f.radius_m) }
            }
            Background::Off => unsafe { gs26_proximity_stop() },
        }
    }
    pub fn open_settings() {
        unsafe { gs26_proximity_open_settings() }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use ::jni::objects::{JClass, JObject, JString, JValue};
    use ::jni::signature::RuntimeMethodSignature;
    use ::jni::strings::JNIString;
    use ::jni::{Env, JavaVM};
    use ndk_context::android_context;

    const CLASS: &str = "com.ubseds.gs26.ProximityBridge";

    /// Calls a static method on `ProximityBridge` (see [`call_class`]).
    fn call<R>(
        method: &str,
        sig: &str,
        args: &[JValue<'_>],
        read: impl for<'a> FnOnce(&mut Env<'a>, ::jni::objects::JValueOwned<'a>) -> Option<R>,
    ) -> Option<R> {
        call_class(CLASS, method, sig, args, read)
    }

    /// Calls a static method on an app class (loaded with the app's class
    /// loader), prepending the app Context when the signature starts with
    /// one. None on any JNI failure. Also used by `recovery_search_native`.
    pub fn call_class<R>(
        class_name: &str,
        method: &str,
        sig: &str,
        args: &[JValue<'_>],
        read: impl for<'a> FnOnce(&mut Env<'a>, ::jni::objects::JValueOwned<'a>) -> Option<R>,
    ) -> Option<R> {
        let ctx = android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        vm.attach_current_thread(|env| -> ::jni::errors::Result<Option<R>> {
            let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
            let result = (|| {
                let parsed = RuntimeMethodSignature::from_str(sig).ok()?;
                let loader = env
                    .call_method(
                        &context,
                        ::jni::jni_str!("getClassLoader"),
                        ::jni::jni_sig!("()Ljava/lang/ClassLoader;"),
                        &[],
                    )
                    .and_then(|v| v.l())
                    .ok()?;
                let name: JString<'_> = env.new_string(class_name).ok()?;
                let class = env
                    .call_method(
                        &loader,
                        ::jni::jni_str!("loadClass"),
                        ::jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                        &[JValue::Object(&JObject::from(name))],
                    )
                    .and_then(|v| v.l())
                    .ok()?;
                let class = unsafe { JClass::from_raw(env, class.into_raw().cast()) };
                let mut all = Vec::with_capacity(args.len() + 1);
                if sig.starts_with("(Landroid/content/Context;") {
                    all.push(JValue::Object(&context));
                }
                all.extend_from_slice(args);
                let value = env
                    .call_static_method(
                        &class,
                        JNIString::from(method),
                        parsed.method_signature(),
                        &all,
                    )
                    .ok()?;
                read(env, value)
            })();
            if env.exception_check() {
                let _ = env.exception_clear();
            }
            let _ = context.into_raw();
            Ok(result)
        })
        .ok()
        .flatten()
    }

    /// ProximityBridge.permissionState: 0 not asked, 1 denied, 2 while in
    /// use, 3 all the time, 4 no location hardware.
    pub fn permission() -> Permission {
        match call(
            "permissionState",
            "(Landroid/content/Context;)I",
            &[],
            |_, v| v.i().ok(),
        ) {
            Some(1) => Permission::Denied,
            Some(2) => Permission::Foreground,
            Some(3) => Permission::Background,
            Some(4) => Permission::Unsupported,
            _ => Permission::NotDetermined,
        }
    }
    pub fn request_permission(background: bool) {
        let _ = call(
            "requestPermission",
            "(Landroid/content/Context;Z)V",
            &[JValue::Bool(background)],
            |_, _| Some(()),
        );
    }
    pub fn own_fix() -> Option<OwnFix> {
        let fix = crate::telemetry_dashboard::gps_android::recent_fix(
            super::super::proximity_lock::OWN_FIX_FRESH_MS as u64,
        )?;
        let at_ms = crate::telemetry_dashboard::gps_android::latest_fix_time_ms()?;
        Some(OwnFix {
            lat: fix.latitude,
            lon: fix.longitude,
            accuracy_m: fix.accuracy_m,
            at_ms,
        })
    }
    pub fn set_background(want: Background) {
        let _ = match want {
            // The service and its location updates; the pad is not used on
            // Android (fixed 10 s updates, no geofence).
            Background::Location(_) => call(
                "start",
                "(Landroid/content/Context;)V",
                &[],
                |_, _| Some(()),
            ),
            Background::Off => call("stop", "(Landroid/content/Context;)V", &[], |_, _| Some(())),
        };
    }
    pub fn open_settings() {
        let _ = call(
            "openSettings",
            "(Landroid/content/Context;)V",
            &[],
            |_, _| Some(()),
        );
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod imp {
    use super::*;
    /// Desktop and web: the view supplies the fix; there is no background.
    pub fn permission() -> Permission {
        Permission::NotDetermined
    }
    pub fn request_permission(_background: bool) {}
    pub fn own_fix() -> Option<OwnFix> {
        None
    }
    pub fn set_background(_want: Background) {}
    pub fn open_settings() {}
}

#[cfg(target_os = "android")]
pub(crate) use imp::call_class;

/// True on iOS and Android, where the native layer owns permission, the fix
/// and background operation.
pub(crate) const NATIVE_MOBILE: bool = cfg!(any(target_os = "ios", target_os = "android"));

pub(crate) fn permission() -> Permission {
    imp::permission()
}
pub(crate) fn request_permission(background: bool) {
    imp::request_permission(background)
}
pub(crate) fn own_fix() -> Option<OwnFix> {
    imp::own_fix()
}

/// The native fix and which source gave it (for the app's log).
pub(crate) fn own_fix_with_source() -> Option<(OwnFix, &'static str)> {
    #[cfg(target_os = "ios")]
    {
        imp::own_fix_with_source()
    }
    #[cfg(target_os = "android")]
    {
        imp::own_fix().map(|f| (f, "Android location (shared with the map)"))
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        imp::own_fix().map(|f| (f, "none"))
    }
}
pub(crate) fn set_background(want: Background) {
    imp::set_background(want)
}
pub(crate) fn open_settings() {
    imp::open_settings()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_compare_with_a_movement_tolerance() {
        let a = Fence {
            lat: 42.0,
            lon: -78.0,
            radius_m: 180.0,
        };
        let moved = Fence {
            lat: 42.0001,
            lon: -78.0,
            ..a
        };
        assert!(
            a.close_to(&moved, 25.0),
            "11 m of rocket GPS jitter keeps the fence"
        );
        assert!(!a.close_to(&Fence { lat: 42.001, ..a }, 25.0));
        assert!(!a.close_to(
            &Fence {
                radius_m: 300.0,
                ..a
            },
            25.0
        ));
        assert_eq!(
            NATIVE_MOBILE,
            cfg!(any(target_os = "ios", target_os = "android"))
        );
    }

    #[test]
    fn background_requests_compare_with_and_without_a_fence() {
        let a = Fence {
            lat: 42.0,
            lon: -78.0,
            radius_m: 180.0,
        };
        let moved = Fence { lat: 42.0001, ..a };
        assert!(Background::Off.same_as(&Background::Off, 25.0));
        assert!(Background::Location(None).same_as(&Background::Location(None), 25.0));
        assert!(Background::Location(Some(a)).same_as(&Background::Location(Some(moved)), 25.0));
        assert!(!Background::Location(None).same_as(&Background::Off, 25.0));
        assert!(!Background::Location(None).same_as(&Background::Location(Some(a)), 25.0));
        assert!(
            !Background::Location(Some(a))
                .same_as(&Background::Location(Some(Fence { lat: 42.01, ..a })), 25.0)
        );
    }
}

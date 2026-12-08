#![allow(dead_code)]
#![cfg(target_os = "android")]

use ::jni::objects::{JClass, JObject, JString, JValue};
use ::jni::signature::RuntimeMethodSignature;
use ::jni::strings::JNIString;
use ::jni::sys::{jdouble, jfloat, jint, jlong};
use ::jni::{Env, EnvUnowned, JavaVM};
use ndk_context::android_context;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static LAT_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static LON_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static GPS_ALT_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static BARO_ALT_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static HEADING_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static ACCURACY_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
/// Wall-clock time the latest location was measured (Android `Location.time`).
static FIX_TIME_MS: AtomicU64 = AtomicU64::new(0);
/// Speed (m/s) and true bearing (degrees) of the latest fix (NaN: not known),
/// from LocationShim.nativeOnLocationMotion, sent just before each location.
static SPEED_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static COURSE_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
/// The location permission (LocationShim events): without it there is no
/// source, and the held fix is dropped.
static PERMITTED: AtomicBool = AtomicBool::new(true);
// LocationShim.kt event codes (location_diag.rs android_location_event).
const EVENT_STARTED: i32 = 1;
const EVENT_PERMISSION_MISSING: i32 = 3;
const EVENT_PERMISSION_REFUSED: i32 = 4;

const LOCATION_SHIM_CLASS_DOT: &str = "com.ubseds.gs26.LocationShim";

fn with_android_env<R>(f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> R) -> Option<R> {
    let ctx = android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
    vm.attach_current_thread(|env| -> ::jni::errors::Result<R> {
        let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
        let result = f(env, &context);
        let _ = context.into_raw();
        Ok(result)
    })
    .ok()
}

fn call_static_void(method: &str, sig: &str, args: &[JValue<'_>]) {
    let _ = with_android_env(|env, context| {
        let method_name = method;
        let method = JNIString::from(method_name);
        let parsed_sig = match RuntimeMethodSignature::from_str(sig) {
            Ok(sig) => sig,
            Err(err) => {
                eprintln!("Android bridge signature parse failed: {err}");
                return;
            }
        };
        let class_loader = match env
            .call_method(
                context,
                ::jni::jni_str!("getClassLoader"),
                ::jni::jni_sig!("()Ljava/lang/ClassLoader;"),
                &[],
            )
            .and_then(|value| value.l())
        {
            Ok(loader) => loader,
            Err(err) => {
                eprintln!("Android class loader lookup failed: {err}");
                return;
            }
        };
        let class_name: JString<'_> = match env.new_string(LOCATION_SHIM_CLASS_DOT) {
            Ok(name) => name,
            Err(err) => {
                eprintln!("Android bridge class name creation failed: {err}");
                return;
            }
        };
        let class = match env
            .call_method(
                &class_loader,
                ::jni::jni_str!("loadClass"),
                ::jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                &[JValue::Object(&JObject::from(class_name))],
            )
            .and_then(|value| value.l())
        {
            Ok(class) => class,
            Err(err) => {
                eprintln!("Android bridge class lookup failed: {err}");
                return;
            }
        };
        let class = unsafe { JClass::from_raw(env, class.into_raw().cast()) };
        let mut owned_args = Vec::with_capacity(args.len() + 1);
        if sig.starts_with("(Landroid/content/Context;") {
            owned_args.push(JValue::Object(context));
        }
        owned_args.extend_from_slice(args);
        if let Err(err) =
            env.call_static_method(&class, &method, parsed_sig.method_signature(), &owned_args)
        {
            eprintln!("Android bridge call {method_name} failed: {err}");
        }
    });
}

pub fn start() {
    call_static_void("start", "(Landroid/content/Context;)V", &[]);
}

pub fn stop() {
    call_static_void("stop", "()V", &[]);
}

/// A location view is on screen (docs/native-map-and-gse.md "Location modes").
pub fn set_view_active(active: bool) {
    call_static_void("setViewActive", "(Z)V", &[JValue::Bool(active)]);
}

/// Speed, course, accuracy and time of the latest fix.
pub fn latest_motion() -> Option<crate::telemetry_dashboard::gps::DeviceMotion> {
    let at = FIX_TIME_MS.load(Ordering::Acquire);
    crate::telemetry_dashboard::gps::DeviceMotion::from_raw(
        f64::from_bits(SPEED_BITS.load(Ordering::Relaxed)),
        f64::from_bits(COURSE_BITS.load(Ordering::Relaxed)),
        f64::from_bits(ACCURACY_BITS.load(Ordering::Relaxed)),
        at as i64,
    )
}

pub fn set_keep_screen_on(enabled: bool) {
    call_static_void(
        "setKeepScreenOn",
        "(Landroid/content/Context;Z)V",
        &[JValue::Bool(enabled)],
    );
}

pub fn latest_heading_deg() -> Option<f64> {
    let v = f64::from_bits(HEADING_BITS.load(Ordering::Relaxed));
    if v.is_finite() { Some(v) } else { None }
}

/// The viewer's fix of this session for the map, or none without the
/// location permission. gps.rs polls it.
pub fn session_location() -> Option<(f64, f64)> {
    if !PERMITTED.load(Ordering::Acquire) {
        return None;
    }
    latest_location()
}

pub fn latest_location() -> Option<(f64, f64)> {
    let lat = f64::from_bits(LAT_BITS.load(Ordering::Relaxed));
    let lon = f64::from_bits(LON_BITS.load(Ordering::Relaxed));
    crate::geo_position::valid_position(Some((lat, lon)))
}

/// The latest location from the app's own location listener, if it was
/// measured within `max_age_ms`. A cached last-known location keeps its
/// original time, so an old one is never reported as recent.
pub fn recent_fix(max_age_ms: u64) -> Option<crate::telemetry_dashboard::gps::DeviceFix> {
    let fixed_at = FIX_TIME_MS.load(Ordering::Acquire);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    if fixed_at == 0 || now.abs_diff(fixed_at) > max_age_ms {
        return None;
    }
    let (latitude, longitude) = latest_location()?;
    let gps_altitude = f64::from_bits(GPS_ALT_BITS.load(Ordering::Relaxed));
    let accuracy = f64::from_bits(ACCURACY_BITS.load(Ordering::Relaxed));
    crate::telemetry_dashboard::gps::DeviceFix {
        latitude,
        longitude,
        altitude_m: gps_altitude.is_finite().then_some(gps_altitude),
        accuracy_m: accuracy.is_finite().then_some(accuracy),
    }
    .checked()
}

/// When the latest location was measured (wall clock, ms), if any.
pub fn latest_fix_time_ms() -> Option<i64> {
    let fixed_at = FIX_TIME_MS.load(Ordering::Acquire);
    (fixed_at != 0).then_some(fixed_at as i64)
}

/// The GPS altitude alone (height above the WGS84 ellipsoid, as Android's
/// `Location.getAltitude()` gives it), never the barometric estimate: the 3D
/// map places the viewer by it.
pub fn latest_gps_altitude_m() -> Option<f64> {
    let gps = f64::from_bits(GPS_ALT_BITS.load(Ordering::Relaxed));
    gps.is_finite().then_some(gps)
}

pub fn latest_altitude_m() -> Option<f64> {
    let baro = f64::from_bits(BARO_ALT_BITS.load(Ordering::Relaxed));
    if baro.is_finite() {
        return Some(baro);
    }
    let gps = f64::from_bits(GPS_ALT_BITS.load(Ordering::Relaxed));
    if gps.is_finite() { Some(gps) } else { None }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ubseds_gs26_LocationShim_nativeOnLocationUpdate(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
    lat: jdouble,
    lon: jdouble,
    altitude_m: jdouble,
    accuracy_m: jdouble,
    fix_time_ms: jlong,
) {
    // A location without a fix (0, 0 or not a number) never replaces the last
    // fix, nor does a previous session's last-known location (gps.rs).
    let this_session = crate::telemetry_dashboard::gps::fix_of_this_session(
        fix_time_ms,
        crate::telemetry_dashboard::gps::session_start_ms(),
    );
    if !this_session {
        return;
    }
    if crate::geo_position::valid_lat_lon(lat, lon) {
        LAT_BITS.store(lat.to_bits(), Ordering::Relaxed);
        LON_BITS.store(lon.to_bits(), Ordering::Relaxed);
        ACCURACY_BITS.store(accuracy_m.to_bits(), Ordering::Relaxed);
        FIX_TIME_MS.store(fix_time_ms.max(0) as u64, Ordering::Release);
    }
    if altitude_m.is_finite() {
        GPS_ALT_BITS.store(altitude_m.to_bits(), Ordering::Relaxed);
    } else {
        GPS_ALT_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
    }
}

/// The motion of the location about to be delivered (NaN: not known).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ubseds_gs26_LocationShim_nativeOnLocationMotion(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
    speed_mps: jdouble,
    course_deg: jdouble,
    _fix_time_ms: jlong,
) {
    SPEED_BITS.store(speed_mps.to_bits(), Ordering::Relaxed);
    COURSE_BITS.store(course_deg.to_bits(), Ordering::Relaxed);
}

/// A location event from LocationShim.kt / ProximityService.kt for the app's
/// log (codes: location_diag.rs `android_location_event`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ubseds_gs26_LocationShim_nativeOnLocationEvent(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
    code: jint,
    value: jint,
) {
    match code {
        EVENT_STARTED => PERMITTED.store(true, Ordering::Release),
        EVENT_PERMISSION_MISSING | EVENT_PERMISSION_REFUSED => {
            PERMITTED.store(false, Ordering::Release);
            LAT_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
            LON_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
        }
        _ => {}
    }
    super::location_diag::log_android_event(code, value);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ubseds_gs26_LocationShim_nativeOnBarometricAltitudeUpdate(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
    altitude_m: jdouble,
) {
    if altitude_m.is_finite() {
        BARO_ALT_BITS.store(altitude_m.to_bits(), Ordering::Relaxed);
    } else {
        BARO_ALT_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ubseds_gs26_LocationShim_nativeOnHeadingUpdate(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
    heading_deg: jfloat,
) {
    let deg = f64::from(heading_deg);
    if deg.is_finite() {
        HEADING_BITS.store(deg.to_bits(), Ordering::Relaxed);
    }
}

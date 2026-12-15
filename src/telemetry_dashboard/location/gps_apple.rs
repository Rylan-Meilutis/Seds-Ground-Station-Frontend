use dioxus_signals::{Signal, WritableExt};
use std::sync::atomic::{AtomicU64, Ordering};

unsafe extern "C" {
    fn gs26_location_start(cb: extern "C" fn(f64, f64, f64));
    fn gs26_heading_start(cb: extern "C" fn(f64));
    fn gs26_location_auth_status() -> i32;
    fn gs26_last_horizontal_accuracy() -> f64;
    fn gs26_last_location_unix_s() -> f64;
    fn gs26_last_speed_mps() -> f64;
    fn gs26_last_course_deg() -> f64;
    fn gs26_location_set_view_active(active: i32);
}

// NOTE:
// We intentionally keep this as `static mut` and ONLY use it to *best-effort* write.
// We never unwrap in the callback, and we detach it in `stop()`.
static mut GPS_SIGNAL: Option<Signal<Option<(f64, f64)>>> = None;
static LAT_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static LON_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static GPS_ALT_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
static HEADING_BITS: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());
/// Counts delivered locations; zero means CoreLocation has delivered none yet.
static FIX_SEQ: AtomicU64 = AtomicU64::new(0);
/// A delivered location older than this is a cached reading, not a fresh fix.
/// The dashboard's own CoreLocation session usually has one already; a station
/// position does not move, so a reading this recent is reused immediately.
const ONE_SHOT_MAX_AGE_S: f64 = 60.0;

extern "C" fn on_loc(lat: f64, lon: f64, alt_m: f64) {
    // CoreLocation without a fix (kCLLocationCoordinate2DInvalid, a zeroed
    // coordinate) is no position: it neither replaces the last fix nor
    // reaches the map.
    if !crate::geo_position::valid_lat_lon(lat, lon) {
        return;
    }
    // A previous session's cached location (CoreLocation's `location`, often
    // the first delivery after start) is no fix of this one (gps.rs).
    let at_s = unsafe { gs26_last_location_unix_s() };
    if !crate::telemetry_dashboard::gps::fix_of_this_session(
        (at_s * 1000.0) as i64,
        crate::telemetry_dashboard::gps::session_start_ms(),
    ) {
        return;
    }
    LAT_BITS.store(lat.to_bits(), Ordering::Relaxed);
    LON_BITS.store(lon.to_bits(), Ordering::Relaxed);
    if alt_m.is_finite() {
        GPS_ALT_BITS.store(alt_m.to_bits(), Ordering::Relaxed);
    } else {
        GPS_ALT_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
    }
    FIX_SEQ.fetch_add(1, Ordering::Release);

    unsafe {
        let Some(mut sig) = GPS_SIGNAL else { return };

        // Never `sig.set(...)` here; it can panic if dropped.
        if let Ok(mut w) = sig.try_write() {
            *w = Some((lat, lon));
        } else {
            // Dropped/unmounted; ignore late callback
        }
    }
}

extern "C" fn on_heading(deg: f64) {
    if deg.is_finite() {
        HEADING_BITS.store(deg.to_bits(), Ordering::Relaxed);
    }
}

/// Start feeding CoreLocation updates into `user_gps`.
/// Safe to call multiple times; it replaces the stored signal.
pub fn start(user_gps: Signal<Option<(f64, f64)>>) {
    unsafe {
        GPS_SIGNAL = Some(user_gps);
        gs26_location_start(on_loc);
        gs26_heading_start(on_heading);
    }
}

/// A location view is on screen (docs/native-map-and-gse.md "Location modes").
pub fn set_view_active(active: bool) {
    unsafe { gs26_location_set_view_active(i32::from(active)) };
}

/// Speed, course, accuracy and time of the latest fix.
pub fn latest_motion() -> Option<crate::telemetry_dashboard::gps::DeviceMotion> {
    if FIX_SEQ.load(Ordering::Acquire) == 0 {
        return None;
    }
    let at = unsafe { gs26_last_location_unix_s() };
    if !at.is_finite() {
        return None;
    }
    crate::telemetry_dashboard::gps::DeviceMotion::from_raw(
        unsafe { gs26_last_speed_mps() },
        unsafe { gs26_last_course_deg() },
        unsafe { gs26_last_horizontal_accuracy() },
        (at * 1000.0) as i64,
    )
}

/// Detach from UI so late callbacks can't panic.
pub fn stop() {
    unsafe {
        GPS_SIGNAL = None;
        // Optional:
        // gs26_location_stop();
    }
}

/// CoreLocation's authorization status values that mean no location at all
/// (location services off reads as denied).
const AUTH_RESTRICTED: i32 = 1;
const AUTH_DENIED: i32 = 2;

/// The viewer's fix of this session for the map, or none once location is
/// denied or restricted (the held fix is dropped with it). gps.rs polls it.
pub fn session_location() -> Option<(f64, f64)> {
    let status = unsafe { gs26_location_auth_status() };
    if status == AUTH_DENIED || status == AUTH_RESTRICTED {
        LAT_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
        LON_BITS.store(f64::NAN.to_bits(), Ordering::Relaxed);
        return None;
    }
    latest_location()
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
#[allow(dead_code)]
pub fn latest_location() -> Option<(f64, f64)> {
    let lat = f64::from_bits(LAT_BITS.load(Ordering::Relaxed));
    let lon = f64::from_bits(LON_BITS.load(Ordering::Relaxed));
    crate::geo_position::valid_position(Some((lat, lon)))
}

/// The dashboard's latest CoreLocation fix (the one the map draws):
/// (lat, lon, accuracy in metres when known, unix seconds of the fix).
#[cfg(target_os = "ios")]
pub fn latest_fix() -> Option<(f64, f64, Option<f64>, f64)> {
    if FIX_SEQ.load(Ordering::Acquire) == 0 {
        return None;
    }
    let (lat, lon) = latest_location()?;
    let accuracy = unsafe { gs26_last_horizontal_accuracy() };
    let at = unsafe { gs26_last_location_unix_s() };
    Some((
        lat,
        lon,
        (accuracy.is_finite() && accuracy >= 0.0).then_some(accuracy),
        at,
    ))
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub fn latest_altitude_m() -> Option<f64> {
    let gps = f64::from_bits(GPS_ALT_BITS.load(Ordering::Relaxed));
    if gps.is_finite() { Some(gps) } else { None }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
#[allow(dead_code)]
pub fn latest_heading_deg() -> Option<f64> {
    let v = f64::from_bits(HEADING_BITS.load(Ordering::Relaxed));
    if v.is_finite() { Some(v) } else { None }
}

/// One explicit reading from CoreLocation. Starts (or re-kicks) the shared
/// location manager, which also triggers the permission prompt, then returns
/// the latest recent location. A stationary device whose session is already
/// running may never deliver a *new* location, so the request does not wait
/// for one when the last reading is recent. CoreLocation keeps feeding the map
/// afterwards exactly as the dashboard's GPS driver already does.
#[cfg(any(target_os = "ios", target_os = "macos"))]
pub async fn one_shot(
    timeout: std::time::Duration,
) -> Result<crate::telemetry_dashboard::gps::DeviceFix, String> {
    const RESTRICTED: i32 = AUTH_RESTRICTED;
    const DENIED: i32 = AUTH_DENIED;
    unsafe { gs26_location_start(on_loc) };
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        match unsafe { gs26_location_auth_status() } {
            DENIED => {
                #[cfg(target_os = "macos")]
                return Err(crate::telemetry_dashboard::gps::LocationFailure::Denied
                    .message()
                    .into());
                #[cfg(target_os = "ios")]
                return Err("Location permission for this device is denied. Allow it in Settings > Privacy > Location Services, use “Use live station GPS”, or enter coordinates.".into());
            }
            RESTRICTED => {
                return Err(
                    "Location access is restricted on this device. Enter coordinates manually."
                        .into(),
                );
            }
            _ => {}
        }
        if FIX_SEQ.load(Ordering::Acquire) != 0 {
            let fixed_at = unsafe { gs26_last_location_unix_s() };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(f64::NAN);
            let recent = (now - fixed_at).abs() <= ONE_SHOT_MAX_AGE_S;
            if let Some((latitude, longitude)) = latest_location().filter(|_| recent) {
                let accuracy = unsafe { gs26_last_horizontal_accuracy() };
                if let Some(fix) = (crate::telemetry_dashboard::gps::DeviceFix {
                    latitude,
                    longitude,
                    altitude_m: latest_altitude_m(),
                    accuracy_m: Some(accuracy),
                })
                .checked()
                {
                    return Ok(fix);
                }
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(crate::telemetry_dashboard::gps::LocationFailure::Timeout
                .message()
                .into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}

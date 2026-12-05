//! Platform side of the lock-screen live status.
//!
//! * iOS: `GS26LiveActivityKit.framework` (liveactivity/apple/Kit), embedded
//!   in the app with the `GS26LiveActivity` widget extension when its
//!   provisioning profile exists. ActivityKit is Swift only, so the app opens
//!   the framework at run time and calls its C entry points; an app built
//!   without it (no profile yet, simulator) finds no framework and shows no
//!   Live Activity.
//! * Android: `LiveStatusBridge` (Kotlin) posts an ongoing, silent, low
//!   priority notification with a chronometer for the T-clock.
//! * Elsewhere: nothing.
#![cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]

/// Whether the system shows the status at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Availability {
    /// Not on this platform, OS too old, or this build has no Live Activity.
    Unsupported,
    /// The user turned Live Activities or notifications off for this app.
    Disabled,
    Enabled,
}

impl Availability {
    fn from_code(code: i32) -> Availability {
        match code {
            2 => Availability::Enabled,
            1 => Availability::Disabled,
            _ => Availability::Unsupported,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    Ios,
    Android,
}

/// Android 16 Live Updates (the promoted notification with a status-bar chip).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveUpdates {
    /// Not Android.
    NotApplicable,
    /// Android 15 or older: the plain ongoing notification.
    OsTooOld,
    /// The user turned Live Updates off for this app.
    TurnedOff,
    Available,
}

impl LiveUpdates {
    /// Kotlin `LiveStatusPolicy.liveUpdates`.
    fn from_code(code: i32) -> LiveUpdates {
        match code {
            2 => LiveUpdates::Available,
            1 => LiveUpdates::TurnedOff,
            _ => LiveUpdates::OsTooOld,
        }
    }
}

/// What the iOS side last saw of its Live Activity (Swift
/// `LiveActivityPhase`, `gs26_live_activity_detail`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunPhase {
    Idle,
    Showing,
    /// iOS refused to start it from the background; it starts once the app
    /// is opened.
    WaitingForForeground,
    /// iOS refused it for another reason ([`RunStatus::reason`]).
    Failed,
    /// The user swiped it off the lock screen.
    DismissedByUser,
    /// Live Activities are off for the app in iOS Settings.
    TurnedOff,
}

impl RunPhase {
    fn from_code(code: i32) -> RunPhase {
        match code {
            1 => RunPhase::Showing,
            2 => RunPhase::WaitingForForeground,
            3 => RunPhase::Failed,
            4 => RunPhase::DismissedByUser,
            5 => RunPhase::TurnedOff,
            _ => RunPhase::Idle,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunStatus {
    pub phase: RunPhase,
    /// Why, for [`RunPhase::Failed`] and [`RunPhase::WaitingForForeground`].
    pub reason: String,
}

/// What this device can do, for Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Capability {
    pub platform: Platform,
    /// "26.4" (iOS) or "14" (Android); empty when unknown.
    pub os_version: String,
    /// iOS: this build embeds `GS26LiveActivityKit` (and its widget extension).
    pub in_build: bool,
    pub availability: Availability,
    pub live_updates: LiveUpdates,
}

#[cfg(target_os = "ios")]
mod imp {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::sync::OnceLock;

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 0x2;
    const RTLD_LOCAL: c_int = 0x4;
    /// build.py embeds it here together with the widget extension.
    const FRAMEWORK: &str =
        "@executable_path/Frameworks/GS26LiveActivityKit.framework/GS26LiveActivityKit";

    type StateFn = unsafe extern "C" fn() -> c_int;
    type UpdateFn = unsafe extern "C" fn(*const c_char) -> c_int;
    type EndFn = unsafe extern "C" fn();
    type DetailFn = unsafe extern "C" fn(*mut c_char, c_int) -> c_int;

    struct Kit {
        state: StateFn,
        update: UpdateFn,
        end: EndFn,
        detail: DetailFn,
    }

    static KIT: OnceLock<Option<Kit>> = OnceLock::new();

    fn kit() -> Option<&'static Kit> {
        KIT.get_or_init(load).as_ref()
    }

    fn load() -> Option<Kit> {
        let path = CString::new(FRAMEWORK).ok()?;
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
        if handle.is_null() {
            return None;
        }
        let symbol = |name: &str| -> Option<*mut c_void> {
            let name = CString::new(name).ok()?;
            let found = unsafe { dlsym(handle, name.as_ptr()) };
            (!found.is_null()).then_some(found)
        };
        let state = symbol("gs26_live_activity_state")?;
        let update = symbol("gs26_live_activity_update")?;
        let end = symbol("gs26_live_activity_end")?;
        let detail = symbol("gs26_live_activity_detail")?;
        // SAFETY: the framework exports these with exactly these C
        // signatures (`@_cdecl` in liveactivity/apple/Kit/LiveActivityBridge.swift).
        unsafe {
            Some(Kit {
                state: std::mem::transmute::<*mut c_void, StateFn>(state),
                update: std::mem::transmute::<*mut c_void, UpdateFn>(update),
                end: std::mem::transmute::<*mut c_void, EndFn>(end),
                detail: std::mem::transmute::<*mut c_void, DetailFn>(detail),
            })
        }
    }

    pub fn availability() -> i32 {
        kit().map_or(0, |kit| unsafe { (kit.state)() })
    }

    pub fn in_build() -> bool {
        kit().is_some()
    }

    unsafe extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
        ) -> c_int;
    }

    /// "26.4", from `kern.osproductversion`.
    pub fn os_version() -> String {
        let Ok(name) = CString::new("kern.osproductversion") else {
            return String::new();
        };
        let mut buffer = [0u8; 32];
        let mut length = buffer.len();
        let status = unsafe {
            sysctlbyname(
                name.as_ptr(),
                buffer.as_mut_ptr().cast(),
                &mut length,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return String::new();
        }
        let end = buffer[..length.min(buffer.len())]
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(length.min(buffer.len()));
        String::from_utf8_lossy(&buffer[..end]).trim().to_string()
    }

    pub fn live_updates() -> i32 {
        0
    }

    pub fn update(json: &str) -> bool {
        let (Some(kit), Ok(json)) = (kit(), CString::new(json)) else {
            return false;
        };
        unsafe { (kit.update)(json.as_ptr()) > 0 }
    }

    pub fn end() {
        if let Some(kit) = kit() {
            unsafe { (kit.end)() }
        }
    }

    /// (phase code, reason) from the framework.
    pub fn detail() -> Option<(i32, String)> {
        let kit = kit()?;
        let mut buffer = [0u8; 256];
        let code = unsafe { (kit.detail)(buffer.as_mut_ptr().cast(), buffer.len() as c_int) };
        let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
        Some((code, String::from_utf8_lossy(&buffer[..end]).into_owned()))
    }
}

#[cfg(target_os = "android")]
mod imp {
    use crate::telemetry_dashboard::proximity_native::call_class;
    use ::jni::JavaVM;
    use ::jni::objects::{JObject, JValue};
    use ndk_context::android_context;

    const CLASS: &str = "com.ubseds.gs26.LiveStatusBridge";

    pub fn availability() -> i32 {
        call_class(
            CLASS,
            "availability",
            "(Landroid/content/Context;)I",
            &[],
            |_, v| v.i().ok(),
        )
        .unwrap_or(0)
    }

    pub fn in_build() -> bool {
        true
    }

    pub fn live_updates() -> i32 {
        call_class(
            CLASS,
            "liveUpdates",
            "(Landroid/content/Context;)I",
            &[],
            |_, v| v.i().ok(),
        )
        .unwrap_or(0)
    }

    pub fn os_version() -> String {
        call_class(
            CLASS,
            "osVersion",
            "()Ljava/lang/String;",
            &[],
            |env, value| {
                let obj = value.l().ok()?;
                if obj.is_null() {
                    return None;
                }
                let text = unsafe { ::jni::objects::JString::from_raw(env, obj.into_raw()) };
                text.try_to_string(env).ok()
            },
        )
        .unwrap_or_default()
    }

    pub fn update(json: &str) -> bool {
        let ctx = android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        // The string must be created inside an attached env.
        vm.attach_current_thread(|env| -> ::jni::errors::Result<bool> {
            let text = env.new_string(json)?;
            let text = JObject::from(text);
            let posted = call_class(
                CLASS,
                "update",
                "(Landroid/content/Context;Ljava/lang/String;)I",
                &[JValue::Object(&text)],
                |_, v| v.i().ok(),
            );
            Ok(posted.is_some_and(|code| code > 0))
        })
        .unwrap_or(false)
    }

    pub fn end() {
        let _ = call_class(CLASS, "end", "(Landroid/content/Context;)V", &[], |_, _| {
            Some(())
        });
    }

    /// The notification has no lifecycle worth reporting.
    pub fn detail() -> Option<(i32, String)> {
        None
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod imp {
    pub fn availability() -> i32 {
        0
    }
    pub fn in_build() -> bool {
        false
    }
    pub fn live_updates() -> i32 {
        0
    }
    pub fn os_version() -> String {
        String::new()
    }
    pub fn update(_json: &str) -> bool {
        false
    }
    pub fn end() {}
    pub fn detail() -> Option<(i32, String)> {
        None
    }
}

pub(crate) fn availability() -> Availability {
    Availability::from_code(imp::availability())
}

/// This device's capability; on the web, the browser tests' stand-in
/// (`window.__gs26LiveStatusCapability`) when one is set, else `None`.
pub(crate) fn capability() -> Option<Capability> {
    let platform = if cfg!(target_os = "ios") {
        Platform::Ios
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else {
        return test_capability();
    };
    Some(Capability {
        platform,
        os_version: imp::os_version(),
        in_build: imp::in_build(),
        availability: availability(),
        live_updates: if platform == Platform::Android {
            LiveUpdates::from_code(imp::live_updates())
        } else {
            LiveUpdates::NotApplicable
        },
    })
}

/// `{platform:"ios"|"android", os_version, in_build, availability, live_updates}`
/// with the native codes. Only the browser tests set it.
#[cfg(target_arch = "wasm32")]
fn test_capability() -> Option<Capability> {
    #[derive(serde::Deserialize)]
    struct Mock {
        platform: String,
        #[serde(default)]
        os_version: String,
        #[serde(default)]
        in_build: bool,
        #[serde(default)]
        availability: i32,
        #[serde(default)]
        live_updates: i32,
    }
    let window = web_sys::window()?;
    let value = js_sys::Reflect::get(&window, &"__gs26LiveStatusCapability".into()).ok()?;
    if value.is_undefined() || value.is_null() {
        return None;
    }
    let json = js_sys::JSON::stringify(&value).ok()?.as_string()?;
    let mock: Mock = serde_json::from_str(&json).ok()?;
    let platform = match mock.platform.as_str() {
        "ios" => Platform::Ios,
        "android" => Platform::Android,
        _ => return None,
    };
    Some(Capability {
        platform,
        os_version: mock.os_version,
        in_build: mock.in_build,
        availability: Availability::from_code(mock.availability),
        live_updates: if platform == Platform::Android {
            LiveUpdates::from_code(mock.live_updates)
        } else {
            LiveUpdates::NotApplicable
        },
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn test_capability() -> Option<Capability> {
    None
}

/// Starts or updates the status with a `LiveStatus` JSON. False when the
/// system did not take it (try again later).
pub(crate) fn update(json: &str) -> bool {
    imp::update(json)
}

pub(crate) fn end() {
    imp::end();
}

/// What the iOS Live Activity last did, for Settings; `None` elsewhere. On the
/// web, the browser tests' stand-in (`run_phase`, `run_reason` in
/// `window.__gs26LiveStatusCapability`).
pub(crate) fn run_status() -> Option<RunStatus> {
    #[cfg(target_arch = "wasm32")]
    let detail = test_run_status();
    #[cfg(not(target_arch = "wasm32"))]
    let detail = imp::detail();
    detail.map(|(code, reason)| RunStatus {
        phase: RunPhase::from_code(code),
        reason: reason.trim().to_string(),
    })
}

#[cfg(target_arch = "wasm32")]
fn test_run_status() -> Option<(i32, String)> {
    let window = web_sys::window()?;
    let value = js_sys::Reflect::get(&window, &"__gs26LiveStatusCapability".into()).ok()?;
    if value.is_undefined() || value.is_null() {
        return None;
    }
    let code = js_sys::Reflect::get(&value, &"run_phase".into())
        .ok()?
        .as_f64()?;
    let reason = js_sys::Reflect::get(&value, &"run_reason".into())
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    Some((code as i32, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_codes_match_the_native_side() {
        // Swift `gs26_live_activity_state` and Kotlin `LiveStatusBridge.availability`.
        assert_eq!(Availability::from_code(2), Availability::Enabled);
        assert_eq!(Availability::from_code(1), Availability::Disabled);
        assert_eq!(Availability::from_code(0), Availability::Unsupported);
        assert_eq!(Availability::from_code(-1), Availability::Unsupported);
        // Kotlin `LiveStatusPolicy.liveUpdates`.
        assert_eq!(LiveUpdates::from_code(2), LiveUpdates::Available);
        assert_eq!(LiveUpdates::from_code(1), LiveUpdates::TurnedOff);
        assert_eq!(LiveUpdates::from_code(0), LiveUpdates::OsTooOld);
        // Swift `LiveActivityPhase`.
        assert_eq!(RunPhase::from_code(0), RunPhase::Idle);
        assert_eq!(RunPhase::from_code(1), RunPhase::Showing);
        assert_eq!(RunPhase::from_code(2), RunPhase::WaitingForForeground);
        assert_eq!(RunPhase::from_code(3), RunPhase::Failed);
        assert_eq!(RunPhase::from_code(4), RunPhase::DismissedByUser);
        assert_eq!(RunPhase::from_code(5), RunPhase::TurnedOff);
        assert_eq!(RunPhase::from_code(-1), RunPhase::Idle);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            assert_eq!(availability(), Availability::Unsupported);
            assert_eq!(capability(), None);
            assert!(!update("{}"));
            assert_eq!(run_status(), None);
            end();
        }
    }
}

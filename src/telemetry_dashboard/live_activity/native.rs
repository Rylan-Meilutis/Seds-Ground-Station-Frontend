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

    struct Kit {
        state: StateFn,
        update: UpdateFn,
        end: EndFn,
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
        // SAFETY: the framework exports these with exactly these C
        // signatures (`@_cdecl` in liveactivity/apple/Kit/LiveActivityBridge.swift).
        unsafe {
            Some(Kit {
                state: std::mem::transmute::<*mut c_void, StateFn>(state),
                update: std::mem::transmute::<*mut c_void, UpdateFn>(update),
                end: std::mem::transmute::<*mut c_void, EndFn>(end),
            })
        }
    }

    pub fn availability() -> i32 {
        kit().map_or(0, |kit| unsafe { (kit.state)() })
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
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod imp {
    pub fn availability() -> i32 {
        0
    }
    pub fn update(_json: &str) -> bool {
        false
    }
    pub fn end() {}
}

pub(crate) fn availability() -> Availability {
    Availability::from_code(imp::availability())
}

/// Starts or updates the status with a `LiveStatus` JSON. False when the
/// system did not take it (try again later).
pub(crate) fn update(json: &str) -> bool {
    imp::update(json)
}

pub(crate) fn end() {
    imp::end();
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
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            assert_eq!(availability(), Availability::Unsupported);
            assert!(!update("{}"));
            end();
        }
    }
}

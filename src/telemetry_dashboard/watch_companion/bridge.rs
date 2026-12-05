//! Platform transport to the paired watch. iOS uses WatchConnectivity
//! (`assets/WatchBridge.m`), Android the Wear Data Layer
//! (`platform/android/kotlin/com/ubseds/gs26/WatchBridge.kt`). Elsewhere the
//! bridge is absent and every call is a no-op.

/// Link state reported by the native side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkState {
    /// This phone platform has a watch bridge at all.
    pub supported: bool,
    /// A watch is paired (iOS) or a Wear node is connected (Android).
    pub paired: bool,
    /// The companion app is installed on the watch (iOS only; Android
    /// reports true once a node advertising `gs26_watch` is seen).
    pub installed: bool,
    /// Messages can be delivered right now.
    pub reachable: bool,
    /// The native session finished activating (iOS WCSession; Android sets
    /// it once the Data Layer answered). Until then `paired` and
    /// `installed` are unknown and read as false.
    pub activated: bool,
    /// The OS just reported the watch app as not installed although the
    /// watch was installed or talked to this phone moments ago; the phone
    /// keeps the link and retries (`InstallHold`). Bit 32, set on the Rust
    /// side only.
    pub retrying: bool,
    /// The raw bits, for diagnostics.
    pub bits: i32,
}

impl LinkState {
    pub fn from_bits(bits: i32) -> Self {
        Self {
            supported: bits & 1 != 0,
            paired: bits & 2 != 0,
            installed: bits & 4 != 0,
            reachable: bits & 8 != 0,
            activated: bits & 16 != 0,
            retrying: bits & 32 != 0,
            bits,
        }
    }

    pub fn summary(self) -> &'static str {
        if self.retrying {
            return "Watch link lost, retrying";
        }
        match (self.supported, self.paired, self.installed, self.reachable) {
            (false, ..) => "Watch apps pair with the iOS and Android apps",
            (true, false, ..) if !self.activated => "Connecting to the watch service…",
            (true, false, ..) => "No paired watch",
            (true, true, false, _) => "Watch app not installed",
            (true, true, true, false) => "Watch app installed, not open",
            (true, true, true, true) => "Watch connected",
        }
    }

    /// One diagnostic line: the raw bits and what each means.
    pub fn debug_text(self) -> String {
        let flag = |on: bool, yes: &str, no: &str| if on { yes.to_owned() } else { no.to_owned() };
        format!(
            "bits 0x{:02x}: {}, {}, {}, {}, {}",
            self.bits,
            flag(self.supported, "bridge", "no bridge"),
            flag(self.activated, "activated", "not activated"),
            flag(self.paired, "paired", "not paired"),
            flag(self.installed, "app installed", "app not installed"),
            flag(self.reachable, "reachable", "not reachable"),
        ) + if self.retrying {
            ", install state unconfirmed (retrying)"
        } else {
            ""
        }
    }
}

#[cfg(target_os = "ios")]
mod imp {
    use std::ffi::{CString, c_char, c_int};
    unsafe extern "C" {
        fn gs26_watch_start();
        fn gs26_watch_publish(json: *const c_char, urgent: c_int);
        fn gs26_watch_take_incoming(buf: *mut c_char, cap: c_int) -> c_int;
        fn gs26_watch_state() -> c_int;
        fn gs26_watch_provision(json: *const c_char);
        fn gs26_watch_send_map(json: *const c_char);
        fn gs26_watch_send_tile(key: *const c_char, path: *const c_char, set: *const c_char);
        fn gs26_watch_take_voice(buf: *mut c_char, cap: c_int) -> c_int;
        fn gs26_watch_send_voice(json: *const c_char);
    }
    pub fn take_voice() -> Option<String> {
        let mut buf = vec![0u8; super::super::protocol::MAX_MESSAGE_BYTES + 1];
        let n = unsafe { gs26_watch_take_voice(buf.as_mut_ptr().cast(), buf.len() as c_int) };
        if n <= 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }
    pub fn send_voice(json: &str) {
        if let Ok(c) = CString::new(json) {
            unsafe { gs26_watch_send_voice(c.as_ptr()) }
        }
    }
    pub fn send_map(json: &str) {
        if let Ok(c) = CString::new(json) {
            unsafe { gs26_watch_send_map(c.as_ptr()) }
        }
    }
    pub fn send_tile(key: &str, path: &str, set: &str) {
        if let (Ok(k), Ok(p), Ok(s)) = (CString::new(key), CString::new(path), CString::new(set)) {
            unsafe { gs26_watch_send_tile(k.as_ptr(), p.as_ptr(), s.as_ptr()) }
        }
    }
    /// WatchConnectivity file transfers need no clean-up.
    pub fn tiles_delivered(_json: &str) {}
    pub fn provision(json: &str) {
        if let Ok(c) = CString::new(json) {
            unsafe { gs26_watch_provision(c.as_ptr()) }
        }
    }
    pub fn start() {
        unsafe { gs26_watch_start() }
    }
    pub fn publish(json: &str, urgent: bool) {
        if let Ok(c) = CString::new(json) {
            unsafe { gs26_watch_publish(c.as_ptr(), urgent as c_int) }
        }
    }
    pub fn take_incoming() -> Option<String> {
        let mut buf = vec![0u8; super::super::protocol::MAX_MESSAGE_BYTES + 1];
        let n = unsafe { gs26_watch_take_incoming(buf.as_mut_ptr().cast(), buf.len() as c_int) };
        if n <= 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }
    pub fn state_bits() -> i32 {
        unsafe { gs26_watch_state() }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use ::jni::objects::{JClass, JObject, JString, JValue};
    use ::jni::signature::RuntimeMethodSignature;
    use ::jni::strings::JNIString;
    use ::jni::{Env, JavaVM};
    use ndk_context::android_context;

    const CLASS: &str = "com.ubseds.gs26.WatchBridge";

    /// Calls a static method on `WatchBridge`, prepending the app Context
    /// when the signature starts with one. Returns None on any JNI failure.
    fn call<R>(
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
                let name: JString<'_> = env.new_string(CLASS).ok()?;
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

    pub fn start() {
        let _ = call(
            "start",
            "(Landroid/content/Context;)V",
            &[],
            |_, _| Some(()),
        );
    }
    pub fn publish(json: &str, urgent: bool) {
        let ctx = android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        // The string must be created inside an attached env.
        let json = json.to_owned();
        let _ = vm.attach_current_thread(|env| -> ::jni::errors::Result<()> {
            let s = env.new_string(&json)?;
            let obj = JObject::from(s);
            let _ = call(
                "publish",
                "(Ljava/lang/String;Z)V",
                &[JValue::Object(&obj), JValue::Bool(urgent)],
                |_, _| Some(()),
            );
            Ok(())
        });
    }
    pub fn provision(json: &str) {
        let ctx = android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        let json = json.to_owned();
        let _ = vm.attach_current_thread(|env| -> ::jni::errors::Result<()> {
            let s = env.new_string(&json)?;
            let obj = JObject::from(s);
            let _ = call(
                "provision",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&obj)],
                |_, _| Some(()),
            );
            Ok(())
        });
    }
    /// Calls a static `WatchBridge` method taking Strings (after the Context).
    fn call_strings(method: &str, sig: &str, values: &[&str]) {
        let ctx = android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        let _ = vm.attach_current_thread(|env| -> ::jni::errors::Result<()> {
            let mut objects = Vec::with_capacity(values.len());
            for v in values {
                objects.push(JObject::from(env.new_string(v)?));
            }
            let args: Vec<JValue<'_>> = objects.iter().map(JValue::Object).collect();
            let _ = call(method, sig, &args, |_, _| Some(()));
            Ok(())
        });
    }
    pub fn send_map(json: &str) {
        call_strings("sendMap", "(Ljava/lang/String;)V", &[json]);
    }
    pub fn send_tile(key: &str, path: &str, set: &str) {
        call_strings(
            "sendTile",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
            &[key, path, set],
        );
    }
    pub fn tiles_delivered(json: &str) {
        call_strings("tilesDelivered", "(Ljava/lang/String;)V", &[json]);
    }
    pub fn send_voice(json: &str) {
        call_strings("sendVoice", "(Ljava/lang/String;)V", &[json]);
    }
    pub fn take_voice() -> Option<String> {
        call("takeVoice", "()Ljava/lang/String;", &[], |env, value| {
            let obj = value.l().ok()?;
            if obj.is_null() {
                return None;
            }
            let s = unsafe { JString::from_raw(env, obj.into_raw()) };
            s.try_to_string(env).ok()
        })
    }
    pub fn take_incoming() -> Option<String> {
        call("takeIncoming", "()Ljava/lang/String;", &[], |env, value| {
            let obj = value.l().ok()?;
            if obj.is_null() {
                return None;
            }
            let s = unsafe { JString::from_raw(env, obj.into_raw()) };
            s.try_to_string(env).ok()
        })
    }
    pub fn state_bits() -> i32 {
        call("state", "()I", &[], |_, value| value.i().ok()).unwrap_or(0)
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod imp {
    pub fn start() {}
    pub fn publish(_json: &str, _urgent: bool) {}
    pub fn provision(_json: &str) {}
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn send_map(_json: &str) {}
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn send_tile(_key: &str, _path: &str, _set: &str) {}
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn tiles_delivered(_json: &str) {}
    pub fn take_incoming() -> Option<String> {
        None
    }
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn take_voice() -> Option<String> {
        None
    }
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn send_voice(_json: &str) {}
    pub fn state_bits() -> i32 {
        0
    }
}

pub fn start() {
    imp::start();
}

pub fn publish(json: &str, urgent: bool) {
    imp::publish(json, urgent);
}

/// Direct-link provisioning (station address and watch token). Delivered
/// through the transport's queued channel so it reaches the watch even after
/// the phone app is suspended; the bridge keeps the latest copy and resends
/// it with every snapshot context.
pub fn provision(json: &str) {
    imp::provision(json);
}

/// Map background: the tile-set manifest (`type: map`). iOS queues it with
/// `transferUserInfo` (key `gs26_map`, replacing an older one), Android
/// puts it in the DataItem `/gs26/map`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn send_map(json: &str) {
    imp::send_map(json);
}

/// Map background: one tile file. iOS `transferFile` with metadata
/// `{gs26_tile: key, set}`, Android a DataItem `/gs26/tile/{z}/{x}/{y}`
/// carrying the bytes as an Asset.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn send_tile(key: &str, path: &str, set: &str) {
    imp::send_tile(key, path, set);
}

/// Map background: the watch confirmed these tiles (JSON array of keys);
/// Android deletes their DataItems.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn tiles_delivered(json: &str) {
    imp::tiles_delivered(json);
}

/// Voice chat relay, watch → phone: the next queued relay message (its own
/// queue: iOS key `gs26_watch_voice`, Android path `/gs26/watch_voice`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn take_voice() -> Option<String> {
    let message = imp::take_voice();
    if message.is_some() {
        note_watch_heard();
    }
    message
}

/// Voice chat relay, phone → watch: delivered only while the watch is
/// reachable, never queued (iOS `sendMessage` key `gs26_voice`, Android
/// `MessageClient` path `/gs26/voice`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn send_voice(json: &str) {
    imp::send_voice(json);
}

/// Drains at most `max` queued watch messages. Anything received proves
/// the watch app is installed and running (`InstallHold`).
pub fn take_incoming(max: usize) -> Vec<String> {
    let messages: Vec<String> = (0..max).map_while(|_| imp::take_incoming()).collect();
    if !messages.is_empty() {
        note_watch_heard();
    }
    messages
}

/// How long the phone keeps treating the watch app as installed after the
/// OS last said so, or after the watch last sent anything, while the OS
/// now says it is not (the watch stays paired). iOS reports
/// `isWatchAppInstalled = NO` after a failed or late companion install
/// (appconduitd) while the watch app is installed and running; a real
/// uninstall shows once this has passed without a word from the watch.
pub const INSTALL_HOLD_MS: f64 = 10.0 * 60_000.0;

/// Never treats one "not installed" as final: while the watch is paired
/// and was installed, or messaged this phone, within [`INSTALL_HOLD_MS`],
/// the link reads as installed with `retrying` set ("Watch link lost,
/// retrying"), so the phone keeps publishing, keeps the watch's settings
/// and its direct-link token, and resumes at once when the watch messages
/// it. Unpairing is never masked.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstallHold {
    last_installed_ms: Option<f64>,
    last_heard_ms: Option<f64>,
}

impl InstallHold {
    /// The watch app sent the phone something.
    pub fn heard(&mut self, now_ms: f64) {
        self.last_heard_ms = Some(now_ms);
    }

    pub fn apply(&mut self, raw: LinkState, now_ms: f64) -> LinkState {
        if !(raw.supported && raw.activated && raw.paired) {
            // Unpaired (or the session is not up yet): nothing to hold.
            if raw.activated && !raw.paired {
                *self = Self::default();
            }
            return raw;
        }
        if raw.installed {
            self.last_installed_ms = Some(now_ms);
            return raw;
        }
        // A reachable watch app is installed and running, whatever
        // isWatchAppInstalled says. In the simulators it reads NO from the
        // start, which kept every map manifest and tile on the phone ("phone
        // sent none yet" on the watch): installed, without the "retrying"
        // flag of a flip after a real install (below).
        if raw.reachable && self.last_installed_ms.is_none() {
            self.last_heard_ms = Some(now_ms);
            return LinkState::from_bits(raw.bits | 4);
        }
        let last = match (self.last_installed_ms, self.last_heard_ms) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        if last.is_some_and(|at| now_ms - at < INSTALL_HOLD_MS) {
            LinkState::from_bits(raw.bits | 4 | 32)
        } else {
            raw
        }
    }
}

static INSTALL_HOLD: std::sync::Mutex<InstallHold> = std::sync::Mutex::new(InstallHold {
    last_installed_ms: None,
    last_heard_ms: None,
});

/// Something arrived from the watch app (a message, a queued transfer or
/// voice): it is installed and running.
pub fn note_watch_heard() {
    let now = crate::telemetry_dashboard::monotonic_now_ms();
    if let Ok(mut hold) = INSTALL_HOLD.lock() {
        hold.heard(now);
    }
}

/// How long a watch that was reachable still counts as reachable. iOS
/// `isReachable` drops for a moment now and then (often in the simulators)
/// while the watch app stays open; without the hold the status flipped
/// between "Watch connected" and "not open" about once a second, and the
/// publish rate with it.
pub const REACHABLE_HOLD_MS: f64 = 5_000.0;

/// Debounces the reachable bit: a drop shorter than [`REACHABLE_HOLD_MS`]
/// is not reported. Becoming reachable is reported at once.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReachabilityFilter {
    last_reachable_ms: Option<f64>,
}

impl ReachabilityFilter {
    pub fn apply(&mut self, raw: LinkState, now_ms: f64) -> LinkState {
        if raw.reachable {
            self.last_reachable_ms = Some(now_ms);
            return raw;
        }
        let held = raw.supported
            && raw.activated
            && raw.paired
            && raw.installed
            && self
                .last_reachable_ms
                .is_some_and(|at| now_ms - at < REACHABLE_HOLD_MS);
        if held {
            LinkState::from_bits(raw.bits | 8)
        } else {
            self.last_reachable_ms = None;
            raw
        }
    }
}

static REACHABILITY: std::sync::Mutex<ReachabilityFilter> =
    std::sync::Mutex::new(ReachabilityFilter {
        last_reachable_ms: None,
    });

pub fn link_state() -> LinkState {
    let now = crate::telemetry_dashboard::monotonic_now_ms();
    let native = LinkState::from_bits(imp::state_bits());
    let raw = INSTALL_HOLD
        .lock()
        .map(|mut hold| hold.apply(native, now))
        .unwrap_or(native);
    REACHABILITY
        .lock()
        .map(|mut filter| filter.apply(raw, now))
        .unwrap_or(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link_idle_reason_for_test(link: LinkState) -> Option<&'static str> {
        super::super::map_sync::link_idle_reason(link)
    }

    #[test]
    fn brief_reachability_drops_are_held() {
        let mut filter = ReachabilityFilter::default();
        let open = LinkState::from_bits(0x1f);
        let closed = LinkState::from_bits(0x17);
        // Never reachable: nothing to hold.
        assert_eq!(filter.apply(closed, 0.0), closed);
        assert_eq!(filter.apply(open, 1_000.0), open);
        // A drop of up to 5 s reads as still connected (the ~1 s flapping).
        for t in [1_500.0, 2_000.0, 5_999.0] {
            assert_eq!(
                filter.apply(closed, t).summary(),
                "Watch connected",
                "t={t}"
            );
        }
        assert_eq!(filter.apply(open, 6_100.0), open);
        assert_eq!(filter.apply(closed, 7_000.0).bits, 0x1f);
        // A real close shows once it lasts.
        assert_eq!(filter.apply(closed, 11_100.0), closed);
        assert_eq!(filter.apply(closed, 11_200.0), closed);
        // Unpaired or uninstalled is never masked.
        assert_eq!(filter.apply(open, 20_000.0), open);
        let unpaired = LinkState::from_bits(1 | 16);
        assert_eq!(filter.apply(unpaired, 20_500.0), unpaired);
    }

    #[test]
    fn a_not_installed_flip_while_the_watch_was_there_keeps_the_link() {
        let mut hold = InstallHold::default();
        let open = LinkState::from_bits(0x1f);
        // Installed and reachable, then iOS says "not installed" (0x1b,
        // then 0x13) after a failed companion install: no stop.
        assert_eq!(hold.apply(open, 0.0), open);
        for (bits, t) in [(0x1b, 1_000.0), (0x13, 2_000.0), (0x13, 300_000.0)] {
            let held = hold.apply(LinkState::from_bits(bits), t);
            assert!(held.installed && held.retrying, "t={t}");
            assert_eq!(held.summary(), "Watch link lost, retrying");
            assert!(held.debug_text().ends_with("(retrying)"));
            assert!(crate::telemetry_dashboard::watch_companion::settings_eligible(true, held));
        }
        // Confirmed only once it lasts without a word from the watch.
        let gone = hold.apply(LinkState::from_bits(0x13), INSTALL_HOLD_MS + 1.0);
        assert!(!gone.installed && !gone.retrying);
        assert_eq!(gone.summary(), "Watch app not installed");
        // The watch messages the phone: back at once, still flagged until
        // the OS agrees, then a plain link again.
        hold.heard(INSTALL_HOLD_MS + 5_000.0);
        let back = hold.apply(LinkState::from_bits(0x13), INSTALL_HOLD_MS + 5_001.0);
        assert!(back.installed && back.retrying);
        let ok = hold.apply(open, INSTALL_HOLD_MS + 6_000.0);
        assert_eq!(ok, open);
        assert!(!ok.retrying);
        // Unpairing is never masked, and forgets the watch.
        let unpaired = LinkState::from_bits(0x11);
        assert_eq!(hold.apply(unpaired, INSTALL_HOLD_MS + 7_000.0), unpaired);
        let fresh = LinkState::from_bits(0x13);
        assert_eq!(hold.apply(fresh, INSTALL_HOLD_MS + 8_000.0), fresh);
        // A reachable watch app is installed even when the OS says not
        // (the simulators), and the hold then covers a later drop.
        let mut sim = InstallHold::default();
        let reachable_not_installed = LinkState::from_bits(1 | 2 | 8 | 16);
        let seen = sim.apply(reachable_not_installed, 0.0);
        assert!(seen.installed && seen.reachable && !seen.retrying);
        assert_eq!(link_idle_reason_for_test(seen), None);
        let later = sim.apply(LinkState::from_bits(1 | 2 | 16), 60_000.0);
        assert!(later.installed && later.retrying);
        // A phone that never saw the app installed believes the OS.
        let mut new = InstallHold::default();
        assert_eq!(new.apply(fresh, 0.0), fresh);
    }

    #[test]
    fn link_state_bits_and_summaries() {
        assert_eq!(LinkState::from_bits(0), LinkState::default());
        let all = LinkState::from_bits(31);
        assert!(all.supported && all.activated && all.paired && all.installed && all.reachable);
        assert_eq!(all.summary(), "Watch connected");
        // Before WCSession activation completes only the bridge bit is set.
        assert_eq!(
            LinkState::from_bits(1).summary(),
            "Connecting to the watch service…"
        );
        assert_eq!(LinkState::from_bits(17).summary(), "No paired watch");
        assert_eq!(
            LinkState::from_bits(19).summary(),
            "Watch app not installed"
        );
        assert_eq!(
            LinkState::from_bits(23).summary(),
            "Watch app installed, not open"
        );
        assert_eq!(
            LinkState::from_bits(23).debug_text(),
            "bits 0x17: bridge, activated, paired, app installed, not reachable"
        );
        assert_eq!(
            LinkState::from_bits(1).debug_text(),
            "bits 0x01: bridge, not activated, not paired, app not installed, not reachable"
        );
        // Desktop/web builds have no bridge.
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            assert!(!link_state().supported);
            assert!(take_incoming(4).is_empty());
        }
    }
}

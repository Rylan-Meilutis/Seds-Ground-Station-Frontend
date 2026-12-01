//! Reconnect pacing for the station link: exponential backoff with jitter,
//! collapsing of repeated identical log lines, "network down" classification
//! of connect errors, and OS network-change wakeups (Apple path monitor,
//! Android connectivity callback, browser online/offline events).
//!
//! Everything here is plain state so the policy is unit tested without a
//! socket; the WebSocket supervisor and the reseed watcher drive it.
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::task::{Context, Poll, Waker};

// ---------------------------------------------------------------------------
// Backoff
// ---------------------------------------------------------------------------

/// Exponential backoff with "equal jitter": failure n waits a random time
/// between half and all of `min(cap, base * 2^n)`. Spreads reconnects from
/// many clients while still guaranteeing at least half the step, and never
/// waits longer than the cap. [`reset`](Self::reset) after a success.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReconnectBackoff {
    base_ms: u64,
    failures: u32,
}

impl ReconnectBackoff {
    pub(crate) const fn new(base_ms: u64) -> Self {
        Self {
            base_ms,
            failures: 0,
        }
    }

    /// Upper bound of the next delay (before jitter).
    pub(crate) fn ceiling_ms(&self, cap_ms: u64) -> u64 {
        let step = self
            .base_ms
            .checked_shl(self.failures.min(32))
            .unwrap_or(u64::MAX);
        step.min(cap_ms)
    }

    /// The delay before the next attempt; `unit` is a jitter draw in `[0, 1]`.
    pub(crate) fn next_delay_ms(&mut self, cap_ms: u64, unit: f64) -> u64 {
        let ceiling = self.ceiling_ms(cap_ms);
        self.failures = self.failures.saturating_add(1);
        let half = ceiling / 2;
        let unit = if unit.is_finite() {
            unit.clamp(0.0, 1.0)
        } else {
            0.0
        };
        half.saturating_add(((ceiling - half) as f64 * unit) as u64)
            .min(ceiling)
    }

    #[cfg(test)]
    pub(crate) fn failures(&self) -> u32 {
        self.failures
    }

    pub(crate) fn reset(&mut self) {
        self.failures = 0;
    }
}

/// A uniform jitter draw in `[0, 1)` from the OS random source.
pub(crate) fn jitter_unit() -> f64 {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        return 0.5;
    }
    (u64::from_le_bytes(bytes) >> 11) as f64 / (1u64 << 53) as f64
}

// ---------------------------------------------------------------------------
// Repeated-line collapsing
// ---------------------------------------------------------------------------

/// Collapses identical log lines: the first is written, repeats inside the
/// window are counted, and one "… repeated N times in S s" line is written
/// when the window ends, a different line arrives, or the caller flushes
/// (for example after the connection comes back).
#[derive(Debug)]
pub(crate) struct RepeatCollapser {
    window_ms: i64,
    current: Option<Repeat>,
}

#[derive(Debug)]
struct Repeat {
    line: String,
    first_ms: i64,
    last_ms: i64,
    suppressed: u32,
}

impl RepeatCollapser {
    pub(crate) const fn new(window_ms: i64) -> Self {
        Self {
            window_ms,
            current: None,
        }
    }

    /// The lines to write now for `line` observed at `now_ms`.
    pub(crate) fn record(&mut self, line: &str, now_ms: i64) -> Vec<String> {
        if let Some(repeat) = &mut self.current
            && repeat.line == line
            && now_ms.saturating_sub(repeat.first_ms) < self.window_ms
        {
            repeat.suppressed = repeat.suppressed.saturating_add(1);
            repeat.last_ms = now_ms;
            return Vec::new();
        }
        let mut out: Vec<String> = self.flush().into_iter().collect();
        out.push(line.to_owned());
        self.current = Some(Repeat {
            line: line.to_owned(),
            first_ms: now_ms,
            last_ms: now_ms,
            suppressed: 0,
        });
        out
    }

    /// The summary of suppressed repeats, if any; forgets the current line.
    pub(crate) fn flush(&mut self) -> Option<String> {
        let repeat = self.current.take()?;
        (repeat.suppressed > 0).then(|| {
            let span_s = (repeat.last_ms.saturating_sub(repeat.first_ms).max(0) + 999) / 1000;
            format!(
                "{} … repeated {} times in {} s",
                repeat.line,
                repeat.suppressed,
                span_s.max(1)
            )
        })
    }
}

// ---------------------------------------------------------------------------
// Error classification
// ---------------------------------------------------------------------------

/// What a connect/read failure says about the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkFailure {
    /// No route: ENETUNREACH/EHOSTUNREACH (the device's network, VPN or
    /// WireGuard tunnel is down). Retrying before the network changes is
    /// pointless, and the operator sees one "network down" notice.
    NetworkDown,
    TimedOut,
    /// The peer or the path dropped an open connection (reset, EOF, missing
    /// TLS close_notify, truncated body). Retryable.
    Dropped,
    Other,
}

/// Classifies an error text from tungstenite, reqwest, hyper or std::io.
/// errno values: ENETUNREACH is 51 on Apple and 101 on Linux/Android,
/// EHOSTUNREACH 65 on Apple and 113 on Linux/Android; Windows uses WSA codes.
pub(crate) fn classify_link_error(text: &str) -> LinkFailure {
    let lower = text.to_ascii_lowercase();
    const DOWN: &[&str] = &[
        "network is unreachable",
        "networkunreachable",
        "no route to host",
        "host is unreachable",
        "hostunreachable",
        "(os error 51)",
        "(os error 65)",
        "(os error 101)",
        "(os error 113)",
        "(os error 10051)",
        "(os error 10065)",
    ];
    if DOWN.iter().any(|needle| lower.contains(needle)) {
        return LinkFailure::NetworkDown;
    }
    if lower.contains("timed out") || lower.contains("timedout") {
        return LinkFailure::TimedOut;
    }
    const DROPPED: &[&str] = &[
        "close_notify",
        "connection reset",
        "connectionreset",
        "broken pipe",
        "unexpected eof",
        "unexpectedeof",
        "incompletemessage",
        "connection closed before message completed",
        "end of file before message length reached",
        "truncated",
        "websocket closed",
        "connection aborted",
    ];
    if DROPPED.iter().any(|needle| lower.contains(needle)) {
        return LinkFailure::Dropped;
    }
    LinkFailure::Other
}

// ---------------------------------------------------------------------------
// OS network-change events
// ---------------------------------------------------------------------------

const PATH_UNKNOWN: u8 = 0;
#[cfg_attr(
    not(any(
        test,
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_arch = "wasm32"
    )),
    allow(dead_code)
)]
const PATH_UP: u8 = 1;
const PATH_DOWN: u8 = 2;

static NETWORK_GENERATION: AtomicU64 = AtomicU64::new(0);
static NETWORK_PATH: AtomicU8 = AtomicU8::new(PATH_UNKNOWN);
static NETWORK_WAITERS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());

/// Called by the platform monitor (any thread) when the OS reports that the
/// device's network path changed. Wakes every reconnect wait at once.
/// (Linux/Windows desktop have no monitor; only tests call it there.)
#[cfg_attr(
    not(any(
        test,
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_arch = "wasm32"
    )),
    allow(dead_code)
)]
pub(crate) fn note_network_path(up: bool) {
    let next = if up { PATH_UP } else { PATH_DOWN };
    let previous = NETWORK_PATH.swap(next, Ordering::AcqRel);
    NETWORK_GENERATION.fetch_add(1, Ordering::AcqRel);
    if previous != next {
        crate::debug_log::append(if up {
            "[network] OS reports the network path is up"
        } else {
            "[network] OS reports the network path is down"
        });
    }
    let waiters = NETWORK_WAITERS
        .lock()
        .map(|mut waiters| std::mem::take(&mut *waiters))
        .unwrap_or_default();
    for waker in waiters {
        waker.wake();
    }
}

pub(crate) fn network_generation() -> u64 {
    NETWORK_GENERATION.load(Ordering::Acquire)
}

/// True only when the OS has said the path is down (unknown counts as up).
pub(crate) fn os_reports_network_down() -> bool {
    NETWORK_PATH.load(Ordering::Acquire) == PATH_DOWN
}

/// Resolves once the network generation moves past `seen`.
pub(crate) struct NetworkChange {
    seen: u64,
}

pub(crate) fn network_changed_since(seen: u64) -> NetworkChange {
    NetworkChange { seen }
}

impl Future for NetworkChange {
    type Output = u64;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u64> {
        let now = network_generation();
        if now != self.seen {
            return Poll::Ready(now);
        }
        if let Ok(mut waiters) = NETWORK_WAITERS.lock() {
            if !waiters.iter().any(|w| w.will_wake(cx.waker())) {
                waiters.push(cx.waker().clone());
            }
        }
        // Re-check after registering so a change between the load and the
        // registration is not missed.
        let now = network_generation();
        if now != self.seen {
            Poll::Ready(now)
        } else {
            Poll::Pending
        }
    }
}

/// Sleeps `delay_ms`, or less if the OS reports a network change after the
/// generation `seen` was read. Returns true when woken by a network change.
pub(crate) async fn sleep_or_network_change(delay_ms: u64, seen: u64) -> bool {
    use futures_util::future::{Either, select};
    #[cfg(target_arch = "wasm32")]
    let timer = gloo_timers::future::TimeoutFuture::new(delay_ms.min(u32::MAX as u64) as u32);
    #[cfg(not(target_arch = "wasm32"))]
    let timer = tokio::time::sleep(std::time::Duration::from_millis(delay_ms));
    matches!(
        select(Box::pin(timer), network_changed_since(seen)).await,
        Either::Right(_)
    )
}

/// Starts the platform's network-path monitor once per process. Platforms
/// without one (Linux/Windows desktop) rely on the capped backoff alone.
pub(crate) fn start_network_monitor() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(platform::start);
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod platform {
    unsafe extern "C" {
        /// `assets/NetworkPathShim.m`: nw_path_monitor on a private queue.
        fn gs26_network_path_start(cb: extern "C" fn(i32));
    }
    extern "C" fn on_path(satisfied: i32) {
        super::note_network_path(satisfied != 0);
    }
    pub(super) fn start() {
        unsafe { gs26_network_path_start(on_path) };
    }
}

#[cfg(target_os = "android")]
mod platform {
    use ::jni::EnvUnowned;
    use ::jni::objects::JClass;

    pub(super) fn start() {
        let _ = crate::telemetry_dashboard::proximity_native::call_class(
            "com.ubseds.gs26.NetworkPathBridge",
            "start",
            "(Landroid/content/Context;)V",
            &[],
            |_, _| Some(()),
        );
    }

    /// `NetworkPathBridge.kt`: the default network became available or lost.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_ubseds_gs26_NetworkPathBridge_nativeOnNetworkChanged(
        _env: EnvUnowned<'_>,
        _class: JClass<'_>,
        available: ::jni::sys::jint,
    ) {
        super::note_network_path(available != 0);
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let online = Closure::<dyn FnMut()>::new(|| super::note_network_path(true));
        let offline = Closure::<dyn FnMut()>::new(|| super::note_network_path(false));
        window.set_ononline(Some(online.as_ref().unchecked_ref()));
        window.set_onoffline(Some(offline.as_ref().unchecked_ref()));
        // Page-lifetime listeners.
        online.forget();
        offline.forget();
    }
}

#[cfg(not(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_arch = "wasm32"
)))]
mod platform {
    pub(super) fn start() {}
}

// ---------------------------------------------------------------------------
// Established-connection counter (resets the backoff)
// ---------------------------------------------------------------------------

static LINKS_ESTABLISHED: AtomicU64 = AtomicU64::new(0);

/// Called when the station WebSocket handshake completes.
pub(crate) fn note_link_established() {
    LINKS_ESTABLISHED.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn links_established() -> u64 {
    LINKS_ESTABLISHED.load(Ordering::Acquire)
}

#[cfg(test)]
#[path = "link_resilience_tests.rs"]
mod tests;

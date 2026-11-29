//! Telemetry queue, reseed and command statics and the dashboard lifetime.
use super::*;

// ============================================================================
// Telemetry queue: decouple high-rate telemetry ingest from UI re-render cadence.
// - WS ingest becomes O(1) and never does large Vec rebuilds.
// - UI flush loop drains at ~120Hz (or as fast as runtime allows).
// ============================================================================
pub(super) static TELEMETRY_QUEUE: Lazy<Mutex<incoming_epoch::TelemetryQueue>> =
    Lazy::new(|| Mutex::new(incoming_epoch::TelemetryQueue::default()));

pub(super) static RESEED_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

pub(super) static RESEED_LIVE_BUFFER: Lazy<Mutex<reseed_buffer::ReseedBuffer>> =
    Lazy::new(|| Mutex::new(reseed_buffer::ReseedBuffer::default()));

pub(super) static RESEED_HISTORY_BRIDGE: Lazy<Mutex<Vec<TelemetryRow>>> =
    Lazy::new(|| Mutex::new(Vec::new()));

pub(super) static RESEED_STATUS: AtomicU8 = AtomicU8::new(0);

pub(super) static RESEED_STATUS_TOKEN: AtomicU64 = AtomicU64::new(0);

pub(super) static RESEED_STATUS_DETAIL: Lazy<Mutex<Option<String>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) static LAST_TELEMETRY_QUEUE_DRAIN_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static DASHBOARD_HAS_CONNECTED: AtomicBool = AtomicBool::new(false);

pub(super) static LAST_WS_CONNECT_WARNING: Lazy<Mutex<Option<String>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) static FRONTEND_NETWORK_METRICS_STATE: Lazy<Mutex<FrontendNetworkMetrics>> =
    Lazy::new(|| Mutex::new(FrontendNetworkMetrics::default()));

pub(super) static TRANSLATION_MISS_QUEUE: Lazy<Mutex<HashSet<String>>> =
    Lazy::new(|| Mutex::new(HashSet::new()));

pub(super) static TRANSLATION_REQUEST_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) static LAST_COMMAND_ACTIVATION: Lazy<Mutex<Option<(CommandOwner, f64)>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) static PENDING_COMMAND_PRESS: Lazy<Mutex<Option<command_owner::PendingCommandPress>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) static COMMAND_KEYBOARD_SOURCES: Lazy<Mutex<command_owner::KeyboardSources>> =
    Lazy::new(|| Mutex::new(command_owner::KeyboardSources::default()));

#[cfg(target_arch = "wasm32")]
pub(super) static PAGE_VISIBILITY_BRIDGE_INSTALLED: AtomicBool = AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
pub(super) static PAGE_VISIBILITY_LAST_POLL_MS: AtomicI64 = AtomicI64::new(0);

#[cfg(target_arch = "wasm32")]
pub(super) static PAGE_VISIBILITY_CACHED: AtomicBool = AtomicBool::new(true);

/// Start over after the webview reloaded its document (see `webview_recovery`):
/// helpers installed into the old page are gone, and a latch whose task died
/// with the old virtual dom must not block the new one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reset_document_scoped_state() {
    data_chart::reset_for_new_document();
    TRANSLATION_REQUEST_ACTIVE.store(false, Ordering::Release);
    DASHBOARD_RUNTIME_PUMP_SCHEDULED.store(false, Ordering::Release);
    DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED.store(false, Ordering::Release);
}

pub(super) const COMMAND_ACTIVATION_DEDUP_MS: f64 = 450.0;

pub(super) const COMMAND_MAX_PRESS_RELEASE_MS: f64 = 650.0;

pub(super) const COMMAND_VISUAL_FEEDBACK_MS: f64 = 700.0;

#[cfg(target_arch = "wasm32")]
pub(super) const PAGE_VISIBILITY_POLL_INTERVAL_MS: i64 = 750;

// ============================================================================
// Dashboard lifetime: STATIC + ALWAYS PRESENT (never Option)
// - Solves: Inner reads before Outer writes -> false Arc -> tasks early-exit
//
// CHANGE: we make "unmount" idempotent (swap) and we also let the CONNECT button
//         explicitly flip alive=false *before* bumping WS_EPOCH, so the WS
//         supervisor won't spawn a new epoch while we're leaving the dashboard.
// ============================================================================
#[derive(Clone)]
pub(super) struct DashboardLife {
    pub(super) alive: Arc<AtomicBool>,
    // bumps on every REAL mount of outer dashboard
    pub(super) r#gen: u64,
}

impl DashboardLife {
    /// Creates a dashboard lifetime marker that is already considered torn down.
    pub(super) fn _new_dead() -> Self {
        Self {
            alive: Arc::new(AtomicBool::new(false)),
            r#gen: 0,
        }
    }
    /// Creates a dashboard lifetime marker for a freshly mounted dashboard.
    pub(super) fn new_alive() -> Self {
        Self {
            alive: Arc::new(AtomicBool::new(true)),
            r#gen: 0,
        }
    }
}

pub(super) static DASHBOARD_LIFE: GlobalSignal<DashboardLife> =
    Signal::global(DashboardLife::new_alive);

#[inline]
/// Returns the current shared dashboard-alive flag.
pub(super) fn dashboard_alive() -> Arc<AtomicBool> {
    DASHBOARD_LIFE.read().alive.clone()
}

#[inline]
/// Replaces the dashboard lifetime flag and bumps the mount generation.
pub(super) fn _set_dashboard_alive(alive: bool) {
    let alive = Arc::new(AtomicBool::new(alive));
    *DASHBOARD_LIFE.write() = DashboardLife {
        alive,
        r#gen: dashboard_gen() + 1,
    };
}

#[inline]
/// Returns the current dashboard mount generation.
pub(super) fn dashboard_gen() -> u64 {
    DASHBOARD_LIFE.read().r#gen
}

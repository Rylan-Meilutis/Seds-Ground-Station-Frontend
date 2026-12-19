//! Dashboard-wide signals and runtime statics.
use super::*;

pub(super) static WS_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(crate) static WS_CONNECTED_SIGNAL: GlobalSignal<bool> = Signal::global(|| false);

pub(super) static SOFTWARE_BUTTONS_ENABLED_SIGNAL: GlobalSignal<bool> = Signal::global(|| false);

pub(super) static ACTION_POLICY_SIGNAL: GlobalSignal<ActionPolicyMsg> =
    Signal::global(ActionPolicyMsg::default_locked);

pub(super) static ALERT_CONDITION_VIEW: GlobalSignal<alert_conditions::View> =
    Signal::global(alert_conditions::View::default);

pub(super) static BOARD_ABORT_SIGNAL: GlobalSignal<BoardAbortSnapshot> =
    Signal::global(BoardAbortSnapshot::default);

/// Abort errors the operator dismissed (HITL), by board and abort time.
/// Display only: Launch still follows the server. A later Abort shows again.
pub(super) static DISMISSED_BOARD_ABORTS: GlobalSignal<std::collections::BTreeSet<(String, u64)>> =
    Signal::global(load_dismissed_board_aborts);

pub(super) static ACTION_POLICY_RESYNC_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(super) static TELEMETRY_RENDER_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(crate) static CHART_RENDER_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(super) static HEADER_CLOCK_TICK: GlobalSignal<u64> = Signal::global(|| 0);

pub(super) static TELEMETRY_RENDER_DIRTY: AtomicBool = AtomicBool::new(false);

pub(super) static CHART_RENDER_DIRTY: AtomicBool = AtomicBool::new(false);

pub(super) static DASHBOARD_RUNTIME_PUMP_SCHEDULED: AtomicBool = AtomicBool::new(false);

pub(super) static DASHBOARD_RUNTIME_DELAYED_PUMP_SCHEDULED: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub(super) struct DashboardRuntimePump {
    pub(super) generation: u64,
    pub(super) sender: futures_channel::mpsc::UnboundedSender<DashboardRuntimeEvent>,
}

pub(super) static NEXT_DASHBOARD_RUNTIME_GENERATION: AtomicU64 = AtomicU64::new(0);

pub(super) static DASHBOARD_RUNTIME_TX: Lazy<Mutex<Option<DashboardRuntimePump>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) fn retire_dashboard_runtime_pump(
    slot: &mut Option<DashboardRuntimePump>,
    generation: u64,
) -> bool {
    if slot
        .as_ref()
        .is_some_and(|pump| pump.generation == generation)
    {
        slot.take();
        true
    } else {
        false
    }
}

#[test]
fn old_connection_cleanup_cannot_remove_restarted_dashboard_pump() {
    let (old_tx, mut old_rx) = futures_channel::mpsc::unbounded();
    let (new_tx, mut new_rx) = futures_channel::mpsc::unbounded();
    let mut slot = Some(DashboardRuntimePump {
        generation: 1,
        sender: old_tx,
    });
    // Installing the replacement drops the old sender and wakes the retiring
    // receiver. Its cleanup runs after the new channel has been installed.
    slot.replace(DashboardRuntimePump {
        generation: 2,
        sender: new_tx,
    });
    assert!(matches!(
        old_rx.try_recv(),
        Err(futures_channel::mpsc::TryRecvError::Closed)
    ));
    assert!(!retire_dashboard_runtime_pump(&mut slot, 1));
    slot.as_ref()
        .unwrap()
        .sender
        .unbounded_send(DashboardRuntimeEvent::Pump)
        .unwrap();
    assert!(matches!(new_rx.try_recv(), Ok(DashboardRuntimeEvent::Pump)));
    assert!(retire_dashboard_runtime_pump(&mut slot, 2));
    assert!(slot.is_none());
}

pub(super) static PENDING_WS_OPEN_EVENTS: Lazy<Mutex<VecDeque<(u64, String)>>> =
    Lazy::new(|| Mutex::new(VecDeque::new()));

pub(super) type PendingWsMessage = (u64, u64, String, incoming_epoch::PacketPermit);

pub(super) static PENDING_WS_MESSAGE_EVENTS: Lazy<Mutex<VecDeque<PendingWsMessage>>> =
    Lazy::new(|| Mutex::new(VecDeque::new()));

pub(super) static SEED_WATCHER_TX: Lazy<Mutex<Option<futures_channel::mpsc::UnboundedSender<()>>>> =
    Lazy::new(|| Mutex::new(None));

pub(super) static SEED_WATCHER_PENDING: AtomicBool = AtomicBool::new(false);

pub(super) static PREFERRED_LANGUAGE: GlobalSignal<String> = Signal::global(|| "en".to_string());

pub(super) static PREFERRED_CLOCK_24H: GlobalSignal<bool> =
    Signal::global(|| persist::get_or(CLOCK_24H_STORAGE_KEY, "off") == "on");

pub(super) static TRANSLATION_CATALOG: GlobalSignal<HashMap<String, String>> =
    Signal::global(HashMap::new);

pub(crate) static APP_THEME_CONFIG: GlobalSignal<layout::ThemeConfig> = Signal::global(|| {
    let stored = persist::get_or(THEME_PRESET_STORAGE_KEY, "default");
    let preset = if stored == "layout" {
        "backend"
    } else {
        &stored
    };
    localized_theme(&layout::ThemeConfig::default(), preset)
});

pub(super) static BUILTIN_THEME_CATALOG: Lazy<layout::ThemePresetCatalog> = Lazy::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/theme_presets.json"
    )))
    .expect("compiled theme preset catalog must be valid JSON")
});

#[cfg(target_arch = "wasm32")]
pub(super) static WS_RAW: GlobalSignal<Option<web_sys::WebSocket>> = Signal::global(|| None);

// Force re-seed of graphs/history from backend.
pub(super) static SEED_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(super) static LAST_DISPLAY_WALL_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static DISPLAY_CLOCK_RESET_PENDING: AtomicBool = AtomicBool::new(false);

pub(super) static GRAPH_HISTORY_GENERATION: AtomicU64 = AtomicU64::new(0);

pub(super) static GRAPH_SERVER_FLOOR_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static GRAPH_CLIENT_FLOOR_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static GRAPH_CLOCK_OFFSET_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static FRONTEND_DATA_CLEAR_EPOCH: GlobalSignal<u64> = Signal::global(|| 0);

pub(super) static LAUNCH_TMINUS_DISPLAY_MIN_MS: AtomicI64 = AtomicI64::new(i64::MAX);

pub(super) static LAUNCH_TMINUS_ZERO_LATCHED: AtomicBool = AtomicBool::new(false);

pub(super) static LAST_TELEMETRY_RENDER_FLUSH_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static LAST_CHART_RENDER_FLUSH_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static HIDDEN_PENDING_WS_STATE: Lazy<Mutex<HiddenPendingWsState>> =
    Lazy::new(|| Mutex::new(HiddenPendingWsState::default()));

#[derive(Default, Clone)]
pub(super) struct HiddenPendingWsState {
    pub(super) flight_state: Option<FlightState>,
    pub(super) launch_clock: Option<LaunchClockMsg>,
    pub(super) board_status: Option<Vec<BoardStatusEntry>>,
    pub(super) network_topology: Option<NetworkTopologyMsg>,
    pub(super) notifications: Option<Vec<PersistentNotification>>,
    pub(super) messages: Option<Vec<PersistentNotification>>,
    pub(super) action_policy: Option<ActionPolicyMsg>,
    pub(super) fill_targets: Option<FillTargetsConfig>,
    pub(super) recording_status: Option<RecordingStatusMsg>,
    pub(super) network_time: Option<NetworkTimeMsg>,
}

#[derive(Clone, Copy)]
pub(super) enum DashboardRuntimeEvent {
    Pump,
}

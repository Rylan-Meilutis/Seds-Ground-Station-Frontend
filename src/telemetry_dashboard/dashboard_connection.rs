use super::*;

// Dashboard tab selection, backend URL configuration, reconnect, and reset state.

// tab <-> string
/// Converts a dashboard tab enum into its persisted string id.
pub(super) fn _main_tab_to_str(tab: MainTab) -> &'static str {
    match tab {
        MainTab::Checklists => "checklists",
        MainTab::State => "state",
        MainTab::ConnectionStatus => "connection-status",
        MainTab::Detailed => "detailed",
        MainTab::NetworkTopology => "network-topology",
        MainTab::Map => "map",
        MainTab::Actions => "actions",
        MainTab::FirmwareUpdate => "firmware-update",
        MainTab::Calibration => "calibration",
        MainTab::Mission => "mission",
        MainTab::VoiceChat => "crew-voice",
        MainTab::StreamManager => "stream-manager",
        MainTab::Media => "media",
        MainTab::Vehicle => "vehicle",
        MainTab::Messages => "messages",
        MainTab::Notifications => "notifications",
        MainTab::Warnings => "warnings",
        MainTab::Errors => "errors",
        MainTab::Data => "data",
        MainTab::DataExport => "data-export",
        MainTab::SequenceHistory => "sequence-history",
        MainTab::LiveDiagrams => "live-diagrams",
        MainTab::RawStreams => "raw-streams",
        MainTab::FlightReview => "flight-review",
    }
}

/// Returns the default label for a dashboard tab when the layout config does not override it.
pub(super) fn _default_main_tab_label(tab: MainTab) -> String {
    let lang = current_language();
    match tab {
        MainTab::Checklists => localized_copy(
            &lang,
            "Checklists",
            "Listas de verificación",
            "Listes de contrôle",
        ),
        MainTab::State => localized_copy(&lang, "Dashboard", "Panel", "Tableau"),
        MainTab::ConnectionStatus => localized_copy(
            &lang,
            "Connection Status",
            "Estado de Conexion",
            "Etat Connexion",
        ),
        MainTab::Detailed => {
            localized_copy(&lang, "Detailed Info", "Info Detallada", "Infos Detaillees")
        }
        MainTab::NetworkTopology => localized_copy(
            &lang,
            "Network Topology",
            "Topologia Red",
            "Topologie Reseau",
        ),
        MainTab::Map => localized_copy(&lang, "Map", "Mapa", "Carte"),
        MainTab::Actions => localized_copy(&lang, "Actions", "Acciones", "Actions"),
        MainTab::FirmwareUpdate => localized_copy(
            &lang,
            "Firmware Update",
            "Actualizacion de Firmware",
            "Mise a jour du micrologiciel",
        ),
        MainTab::Calibration => localized_copy(&lang, "Calibration", "Calibracion", "Calibration"),
        MainTab::Mission => {
            localized_copy(&lang, "Mission Live", "Mision en vivo", "Mission en direct")
        }
        MainTab::StreamManager => localized_copy(
            &lang,
            "Stream Manager",
            "Gestor de transmisión",
            "Gestion du direct",
        ),
        MainTab::VoiceChat => {
            localized_copy(&lang, "Voice Chat", "Chat de voz", "Discussion vocale")
        }
        MainTab::Media => {
            if auth::can_manage_stream() {
                localized_copy(
                    &lang,
                    "Cameras & Recordings",
                    "Cámaras y grabaciones",
                    "Caméras et enregistrements",
                )
            } else {
                localized_copy(
                    &lang,
                    "Share camera",
                    "Compartir cámara",
                    "Partager une caméra",
                )
            }
        }
        MainTab::Vehicle => localized_copy(&lang, "3D replay", "Repetición 3D", "Relecture 3D"),
        MainTab::Messages => localized_copy(&lang, "Messages", "Mensajes", "Messages"),
        MainTab::Notifications => {
            localized_copy(&lang, "Notifications", "Notificaciones", "Notifications")
        }
        MainTab::Warnings => localized_copy(&lang, "Warnings", "Avisos", "Alertes"),
        MainTab::Errors => localized_copy(&lang, "Errors", "Errores", "Erreurs"),
        MainTab::Data => localized_copy(&lang, "Data", "Datos", "Donnees"),
        MainTab::DataExport => {
            localized_copy(&lang, "Data Export", "Exportar datos", "Export de donnees")
        }
        MainTab::SequenceHistory => localized_copy(
            &lang,
            "Sequence history",
            "Historial de secuencias",
            "Historique des sequences",
        ),
        // Saved layouts, URLs and the station's `tab_labels` keep the id `live-diagrams`.
        MainTab::LiveDiagrams => localized_copy(
            &lang,
            "System overview",
            "Vista general del sistema",
            "Vue d'ensemble du système",
        ),
        MainTab::RawStreams => {
            localized_copy(&lang, "Raw streams", "Flujos sin procesar", "Flux bruts")
        }
        MainTab::FlightReview => {
            localized_copy(&lang, "Motor & flight", "Motor y vuelo", "Moteur et vol")
        }
    }
}

/// Resolves the visible label for a dashboard tab from the loaded layout config.
pub(super) fn _main_tab_label(layout: &LayoutConfig, tab: MainTab) -> String {
    layout
        .branding
        .tab_labels
        .get(_main_tab_to_str(tab))
        .map(|label| translate_text(label))
        .unwrap_or_else(|| _default_main_tab_label(tab))
}

/// Resolves the title shown at the top of the dashboard.
pub(super) fn _dashboard_title(layout: &LayoutConfig) -> String {
    layout
        .branding
        .dashboard_title
        .clone()
        .or_else(|| layout.branding.app_name.clone())
        .map(|title| translate_text(&title))
        .unwrap_or_else(|| {
            let lang = current_language();
            localized_copy(
                &lang,
                "Telemetry Dashboard",
                "Panel de Telemetria",
                "Tableau Telemetrie",
            )
        })
}

/// Converts a persisted tab id back into the corresponding enum.
pub(super) fn _main_tab_from_str(s: &str) -> MainTab {
    match s {
        "checklists" => MainTab::Checklists,
        "state" => MainTab::State,
        "connection-status" => MainTab::ConnectionStatus,
        "detailed" => MainTab::Detailed,
        "network-topology" => MainTab::NetworkTopology,
        "map" => MainTab::Map,
        "actions" => MainTab::Actions,
        "firmware-update" => MainTab::FirmwareUpdate,
        "calibration" => MainTab::Calibration,
        "mission" | "live-stream" => MainTab::Mission,
        "crew-voice" => MainTab::VoiceChat,
        "stream-manager" => MainTab::StreamManager,
        "my-dashboard" => MainTab::State,
        "media" => MainTab::Media,
        "vehicle" => MainTab::Vehicle,
        "messages" => MainTab::Messages,
        "notifications" => MainTab::Notifications,
        "warnings" => MainTab::Warnings,
        "errors" => MainTab::Errors,
        "data" => MainTab::Data,
        "data-export" => MainTab::DataExport,
        "sequence-history" => MainTab::SequenceHistory,
        "live-diagrams" => MainTab::LiveDiagrams,
        "raw-streams" => MainTab::RawStreams,
        "flight-review" => MainTab::FlightReview,
        _ => MainTab::State,
    }
}

/// Returns whether a tab is enabled by the loaded layout config.
pub(super) fn _layout_main_tab_enabled(layout: &LayoutConfig, tab: MainTab) -> bool {
    let listed = layout
        .main_tabs
        .iter()
        .any(|id| _main_tab_from_str(id) == tab);
    listed && (tab != MainTab::NetworkTopology || layout.network_tab.enabled)
}

/// Returns whether the actions tab has at least one command the current session may send.
pub(super) fn _actions_tab_has_visible_actions(
    layout: &LayoutConfig,
    abort_only_mode: bool,
) -> bool {
    let _ = abort_only_mode;
    auth::can_view_actions() && !layout.actions_tab.actions.is_empty()
}

pub(super) fn _calibration_tab_visible(calibration_has_sensors: Option<bool>) -> bool {
    auth::can_view_calibration() && calibration_has_sensors.unwrap_or(true)
}

/// The viewer's page layout for one station: order, which pages are in the
/// top bar and which are switched off. Version 0 is a layout saved before
/// pages had defaults: everything it does not hide stays on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct DashboardCustomization {
    #[serde(default)]
    pub(super) order: Vec<String>,
    #[serde(default)]
    pub(super) hidden: Vec<String>,
    /// Pages in the top bar (the rest are under More). Empty: the defaults.
    #[serde(default)]
    pub(super) primary: Vec<String>,
    /// Pages switched on that are off by default.
    #[serde(default)]
    pub(super) shown: Vec<String>,
    #[serde(default)]
    pub(super) version: u32,
}

pub(super) const DASHBOARD_CUSTOMIZATION_VERSION: u32 = 1;

impl Default for DashboardCustomization {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            hidden: Vec::new(),
            primary: Vec::new(),
            shown: Vec::new(),
            version: DASHBOARD_CUSTOMIZATION_VERSION,
        }
    }
}

/// Pages in the top bar by default: the state dashboard, commands, live data
/// and the map. Everything else that is on sits under More.
pub(super) fn _default_primary_tab(tab: MainTab) -> bool {
    matches!(
        tab,
        MainTab::State | MainTab::Actions | MainTab::Data | MainTab::Map
    )
}

/// Specialist and review pages start switched off; Settings → Layout turns
/// them on. Operational pages and alerts start on.
pub(super) fn _default_enabled_tab(tab: MainTab) -> bool {
    !matches!(
        tab,
        MainTab::Detailed
            | MainTab::NetworkTopology
            | MainTab::Vehicle
            | MainTab::DataExport
            | MainTab::SequenceHistory
            | MainTab::LiveDiagrams
            | MainTab::RawStreams
            | MainTab::FlightReview
    )
}

impl DashboardCustomization {
    pub(super) fn is_hidden(&self, tab: MainTab) -> bool {
        let id = _main_tab_to_str(tab);
        if tab == MainTab::State {
            return false;
        }
        if self.hidden.iter().any(|h| h == id) {
            return true;
        }
        if self.shown.iter().any(|h| h == id) || self.version == 0 {
            return false;
        }
        !_default_enabled_tab(tab)
    }

    pub(super) fn is_primary(&self, tab: MainTab) -> bool {
        if tab == MainTab::State {
            return true;
        }
        if self.primary.is_empty() {
            _default_primary_tab(tab)
        } else {
            self.primary.iter().any(|id| id == _main_tab_to_str(tab))
        }
    }

    /// Turn a page on (and keep it on when its default is off).
    pub(super) fn show(&mut self, tab: MainTab) {
        let id = _main_tab_to_str(tab).to_string();
        self.hidden.retain(|h| *h != id);
        if !_default_enabled_tab(tab) && !self.shown.contains(&id) {
            self.shown.push(id);
        }
    }
}

pub(super) fn dashboard_customization_key() -> String {
    let suffix: String = UrlConfig::base_http()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    format!("gs26_dashboard_customization_v1_{suffix}")
}

pub(super) fn ground_station_view_key() -> String {
    format!("{}_ground_station_view", dashboard_customization_key())
}

pub(super) fn streamer_mode_key() -> String {
    format!("{}_streamer", dashboard_customization_key())
}

pub(super) fn scoped_main_tab_key() -> String {
    format!("{}_active_tab", dashboard_customization_key())
}

pub(super) fn personal_dashboard_customization_key() -> String {
    let user = auth::current_status()
        .username
        .unwrap_or_else(|| "anonymous".into());
    format!("{}_user_{}", dashboard_customization_key(), user)
}

pub(super) fn load_dashboard_customization() -> DashboardCustomization {
    persist::get_string(&personal_dashboard_customization_key())
        .or_else(|| persist::get_string(&dashboard_customization_key()))
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn save_dashboard_customization(value: &DashboardCustomization) {
    if let Ok(raw) = serde_json::to_string(value) {
        persist::set_string(&personal_dashboard_customization_key(), &raw);
    }
}

pub(super) fn _available_main_tabs(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration_has_sensors: Option<bool>,
) -> Vec<MainTab> {
    let mut tabs = Vec::new();
    for id in &layout.main_tabs {
        let tab = _main_tab_from_str(id);
        if !_layout_main_tab_enabled(layout, tab) || tabs.contains(&tab) {
            continue;
        }
        if tab == MainTab::Actions && !_actions_tab_has_visible_actions(layout, abort_only_mode) {
            continue;
        }
        if tab == MainTab::FirmwareUpdate && !auth::can_send_command("FirmwareUpdate") {
            continue;
        }
        if tab == MainTab::Calibration && !_calibration_tab_visible(calibration_has_sensors) {
            continue;
        }
        tabs.push(tab);
    }
    // These views degrade gracefully when their optional backend endpoints are
    // absent, so older Ground Station layouts gain the new mission tools without
    // requiring an immediate config migration.
    if !tabs.contains(&MainTab::Mission) {
        tabs.insert(0, MainTab::Mission);
    }
    for tab in [
        MainTab::VoiceChat,
        MainTab::Media,
        MainTab::Vehicle,
        MainTab::Checklists,
    ] {
        if !tabs.contains(&tab) {
            tabs.push(tab);
        }
    }
    tabs.retain(|tab| {
        *tab != MainTab::State
            && (*tab != MainTab::VoiceChat || auth::can_join_voice())
            && (*tab != MainTab::Media || (auth::can_publish_camera() || auth::can_manage_stream()))
    });
    if auth::can_manage_stream() && !tabs.contains(&MainTab::StreamManager) {
        tabs.push(MainTab::StreamManager);
    }
    tabs.retain(|tab| *tab != MainTab::StreamManager || auth::can_manage_stream());
    // Older layouts must expose recording export without a server config migration.
    if !tabs.contains(&MainTab::DataExport) {
        tabs.push(MainTab::DataExport);
    }
    // Sequence history is a client view of observed sequence progress.
    if auth::can_view_data() && !tabs.contains(&MainTab::SequenceHistory) {
        tabs.push(MainTab::SequenceHistory);
    }
    // System overview and the raw stream list are read-only views of telemetry
    // the session may already see (docs/live-diagrams.md).
    // The motor and flight summary reads recorded and live telemetry the
    // session may already see (GroundStation26 backend/src/flight_review.rs).
    for tab in [
        MainTab::LiveDiagrams,
        MainTab::RawStreams,
        MainTab::FlightReview,
    ] {
        if auth::can_view_data() && !tabs.contains(&tab) {
            tabs.push(tab);
        }
    }
    tabs.retain(|tab| {
        !matches!(
            tab,
            MainTab::LiveDiagrams | MainTab::RawStreams | MainTab::FlightReview
        ) || auth::can_view_data()
    });
    tabs.insert(0, MainTab::State);
    tabs
}

pub(super) fn open_dashboard_tool(
    tab: MainTab,
    mut active: Signal<MainTab>,
    mut customization: Signal<DashboardCustomization>,
) {
    let mut next = customization.read().clone();
    if next.is_hidden(tab) {
        next.show(tab);
        save_dashboard_customization(&next);
        customization.set(next);
    }
    active.set(tab);
}

pub(super) fn _ordered_available_main_tabs(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration: Option<bool>,
    customization: &DashboardCustomization,
) -> Vec<MainTab> {
    let mut tabs = _available_main_tabs(layout, abort_only_mode, calibration);
    tabs.sort_by_key(|tab| {
        (
            *tab != MainTab::State,
            customization
                .order
                .iter()
                .position(|id| id == _main_tab_to_str(*tab))
                .unwrap_or(usize::MAX),
        )
    });
    tabs
}

/// Computes the final visible tab list after applying layout and auth filtering.
pub(super) fn _configured_main_tabs(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration_has_sensors: Option<bool>,
    customization: &DashboardCustomization,
) -> Vec<MainTab> {
    let available = _available_main_tabs(layout, abort_only_mode, calibration_has_sensors);
    let mut tabs = Vec::new();
    for id in &customization.order {
        let tab = _main_tab_from_str(id);
        if available.contains(&tab) && !tabs.contains(&tab) && !customization.is_hidden(tab) {
            tabs.push(tab);
        }
    }
    for tab in available {
        if !tabs.contains(&tab) && !customization.is_hidden(tab) {
            tabs.push(tab);
        }
    }
    if !customization.is_hidden(MainTab::Messages)
        && !tabs.contains(&MainTab::Messages)
        && let Some(notifications_idx) = tabs.iter().position(|tab| *tab == MainTab::Notifications)
    {
        tabs.insert(notifications_idx, MainTab::Messages);
    }
    // The primary dashboard stays reachable regardless of old tab customization.
    tabs.retain(|tab| {
        *tab != MainTab::State
            && (*tab != MainTab::VoiceChat || auth::can_join_voice())
            && (*tab != MainTab::Media || (auth::can_publish_camera() || auth::can_manage_stream()))
    });
    tabs.insert(0, MainTab::State);
    tabs
}

/// The enabled pages split into the top bar and the More menu, each in the
/// viewer's order.
pub(super) fn _primary_and_more_tabs(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration_has_sensors: Option<bool>,
    customization: &DashboardCustomization,
) -> (Vec<MainTab>, Vec<MainTab>) {
    _configured_main_tabs(
        layout,
        abort_only_mode,
        calibration_has_sensors,
        customization,
    )
    .into_iter()
    .partition(|tab| customization.is_primary(*tab))
}

// ---------- Base URL config ----------
pub struct UrlConfig;

impl UrlConfig {
    /// Normalizes and persists the backend base URL selected by the operator.
    pub fn set_base_url_and_persist(url: String) {
        let clean = normalize_base_url(url);
        let previous = normalize_base_url(UrlConfig::base_http());
        *BASE_URL.write() = clean.clone();
        persist::set_string(BASE_URL_STORAGE_KEY, &clean);
        if !previous.trim().is_empty() && previous != clean {
            clear_frontend_caches();
        }
    }

    /// Returns the stored backend base URL when one exists.
    pub fn _stored_base_url() -> Option<String> {
        persist::get_string(BASE_URL_STORAGE_KEY)
            .map(normalize_base_url)
            .filter(|s| !s.trim().is_empty())
    }

    /// Returns the current HTTP base URL, including platform-specific defaults.
    pub fn base_http() -> String {
        if station_link::is_local() {
            return station_link::LOCAL_BASE.to_string();
        }
        // Track the live signal even when an address is saved, so a verified
        // native handover also refreshes the auth gate and station branding.
        let live_base = BASE_URL.read().clone();
        let base = persist::get_string(BASE_URL_STORAGE_KEY)
            .map(normalize_base_url)
            .unwrap_or(live_base);

        #[cfg(target_arch = "wasm32")]
        if base.is_empty()
            && let Some(window) = web_sys::window()
            && let Ok(origin) = window.location().origin()
        {
            return normalize_base_url(origin);
        }

        #[cfg(not(target_arch = "wasm32"))]
        if base.is_empty() {
            return "http://localhost:3000".to_string();
        }

        base
    }

    /// Returns ws/wss scheme + host[:port] (no path).
    pub fn base_ws() -> String {
        if station_link::is_local() {
            return station_link::LOCAL_BASE.to_string();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let base_http = BASE_URL.read().clone();
            if base_http.is_empty() {
                if let Some(window) = web_sys::window() {
                    let loc = window.location();
                    let protocol = loc.protocol().unwrap_or_else(|_| "http:".to_string());
                    let host = loc.host().unwrap_or_else(|_| "localhost:3000".to_string());
                    let ws_scheme = if protocol == "https:" { "wss" } else { "ws" };
                    return format!("{ws_scheme}://{host}");
                }
                return "ws://localhost:3000".to_string();
            }
        }

        let base_http = UrlConfig::base_http().trim_end_matches('/').to_string();

        if base_http.starts_with("https://") {
            base_http.replacen("https://", "wss://", 1)
        } else if base_http.starts_with("http://") {
            base_http.replacen("http://", "ws://", 1)
        } else if base_http.starts_with("wss://") || base_http.starts_with("ws://") {
            base_http
        } else {
            format!("ws://{base_http}")
        }
    }

    /// Persists the TLS validation override for a specific backend base URL.
    pub fn _set_skip_tls_verify_for_base(base: &str, value: bool) {
        let clean = normalize_base_url(base.to_string());
        if clean.is_empty() {
            return;
        }
        if !clean.starts_with("https://") {
            let key = _tls_skip_key(&clean);
            persist::set_string(&key, "false");
            return;
        }
        let key = _tls_skip_key(&clean);
        persist::set_string(&key, if value { "true" } else { "false" });
    }

    /// Returns whether TLS validation is disabled for a specific backend base URL.
    pub fn _skip_tls_verify_for_base(base: &str) -> bool {
        let clean = normalize_base_url(base.to_string());
        if clean.is_empty() || !clean.starts_with("https://") {
            return false;
        }
        let key = _tls_skip_key(&clean);
        persist::get_string(&key)
            .map(|v| v == "true")
            .unwrap_or(false)
    }

    /// Persists the TLS validation override for the currently selected backend base URL.
    pub fn _set_skip_tls_verify(value: bool) {
        let base = UrlConfig::base_http();
        UrlConfig::_set_skip_tls_verify_for_base(&base, value);
    }

    /// Returns whether TLS validation is disabled for the currently selected backend base URL.
    pub fn _skip_tls_verify() -> bool {
        let base = UrlConfig::base_http();
        UrlConfig::_skip_tls_verify_for_base(&base)
    }
}

/// Builds the persistence key used for the per-backend TLS validation override.
pub(super) fn _tls_skip_key(base: &str) -> String {
    let mut cleaned = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            cleaned.push(ch.to_ascii_lowercase());
        } else {
            cleaned.push('_');
        }
    }
    format!("{_SKIP_TLS_VERIFY_KEY_PREFIX}{cleaned}")
}

pub(super) static BASE_URL: GlobalSignal<String> = Signal::global(String::new);

pub(super) static LAST_WS_ACTIVITY_MONO_MS: AtomicI64 = AtomicI64::new(0);

pub(super) static LAST_TOPOLOGY_ACTIVITY_MONO_MS: AtomicI64 = AtomicI64::new(0);

/// Restarts the WebSocket connection and triggers a fresh telemetry reseed.
pub(super) fn reconnect_and_reload_ui() {
    note_local_ws_disconnect("frontend requested reconnect");

    // Always restart websockets/tasks
    bump_ws_epoch();
    bump_seed_epoch();

    // Native: keep current UI mounted so charts/history remain visible while reseed runs.
}

/// Mirrors the explicit reload button behavior before reconnecting to a backend.
#[cfg(not(target_arch = "wasm32"))]
pub fn clear_and_reconnect_after_connect() {
    hard_reload_dashboard_data();
}

#[cfg(not(target_arch = "wasm32"))]
/// Returns whether the dashboard has ever reached a live backend connection in this process.
pub fn dashboard_has_prior_backend_connection() -> bool {
    DASHBOARD_HAS_CONNECTED.load(Ordering::Relaxed)
}

/// Restarts backend-backed frontend state after login or logout changes.
pub fn reconnect_and_reseed_after_auth_change() {
    reconnect_and_reload_ui();
}

#[cfg(target_arch = "wasm32")]
/// Returns whether the browser should keep dashboard background tasks running on this route.
pub(super) fn web_dashboard_runtime_allowed() -> bool {
    web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .map(|path| path != "/login")
        .unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
/// Native builds always allow the dashboard runtime.
pub(super) fn web_dashboard_runtime_allowed() -> bool {
    true
}

/// Clears runtime telemetry buffers before a reconnect or reseed.
pub(super) fn clear_telemetry_runtime_buffers() {
    if let Ok(mut q) = TELEMETRY_QUEUE.lock() {
        q.clear();
    }
}

pub(super) fn clear_visible_telemetry_history_preserving_bridge() {
    let snapshot = ui_telemetry_rows_snapshot();
    if let Ok(mut bridge) = RESEED_HISTORY_BRIDGE.lock() {
        if let Some(last) = snapshot.last() {
            let cutoff = last.timestamp_ms - 15_000;
            *bridge = snapshot
                .into_iter()
                .filter(|row| row.timestamp_ms >= cutoff)
                .collect();
        } else {
            bridge.clear();
        }
    }
    clear_visible_telemetry_history_without_bridge();
}

pub(super) fn clear_visible_telemetry_history_without_bridge() {
    if let Ok(mut bridge) = RESEED_HISTORY_BRIDGE.lock() {
        bridge.clear();
    }
    if let Ok(mut live) = RESEED_LIVE_BUFFER.lock() {
        live.clear();
    }
    if let Ok(mut store) = UI_TELEMETRY_STORE.lock() {
        store.replace_from_rows(&[]);
    }
    persist::_remove(TELEMETRY_CACHE_STORAGE_KEY);
    LAST_TELEMETRY_CACHE_PERSIST_MS.store(0, Ordering::Relaxed);
    reset_latest_telemetry(&[]);
    clear_map_rocket_marker();
    charts_cache_clear_active();
    bump_render_epoch();
}

pub(super) fn clear_map_rocket_marker() {
    js_eval(
        r#"
        (function() {
          try {
            window.__gs26_pending_r_lat = NaN;
            window.__gs26_pending_r_lon = NaN;
            if (typeof window.updateGroundMapMarkers === "function") {
              window.updateGroundMapMarkers(
                NaN,
                NaN,
                window.__gs26_user_lat,
                window.__gs26_user_lon
              );
            }
          } catch (e) {}
        })();
        "#,
    );
}

pub fn hard_reload_dashboard_data() {
    clear_telemetry_runtime_buffers();
    clear_visible_telemetry_history_preserving_bridge();
    set_reseed_status_running();
    #[cfg(not(target_arch = "wasm32"))]
    charts_cache_request_refit();
    bump_seed_epoch();
    if WS_SENDER.read().is_none() {
        bump_ws_epoch();
    }
}

/// Clears everything the previous station showed and reconnects: used when
/// a local station (demo, replay file) starts, jumps or ends.
pub(crate) fn reset_dashboard_for_new_station() {
    // A new station (or a local station after a seek) starts its own countdown.
    reset_tminus_display_latch();
    clear_telemetry_runtime_buffers();
    clear_visible_telemetry_history_without_bridge();
    set_reseed_status_running();
    charts_cache_request_refit();
    bump_seed_epoch();
    bump_ws_epoch();
}

// ---------- Cross-platform WS handle ----------
#[derive(Clone)]
pub(super) struct WsSender {
    /// The station's socket; `None` when a local station is selected.
    #[cfg(target_arch = "wasm32")]
    pub(super) ws: Option<web_sys::WebSocket>,
    /// Commands for a local station (demo, replay file), which answers them itself.
    #[cfg(target_arch = "wasm32")]
    pub(super) local: Option<futures_channel::mpsc::UnboundedSender<QueuedCommand>>,

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) tx: tokio::sync::mpsc::UnboundedSender<QueuedCommand>,
}

impl WsSender {
    /// Sends a command over the current WebSocket transport.
    pub(super) fn send_cmd(&self, cmd: &str) -> Result<(), String> {
        self.send_owned(CommandOwner::capture(cmd)?)
    }
    pub(super) fn send_owned(&self, owner: CommandOwner) -> Result<(), String> {
        let queued = QueuedCommand::capture(owner)?;
        queued.owner.check()?;

        #[cfg(target_arch = "wasm32")]
        {
            if let Some(local) = &self.local {
                return local
                    .unbounded_send(queued)
                    .map_err(|_| "ws channel closed".to_string());
            }
            let ws = self.ws.as_ref().ok_or("connection is not open")?;
            if ws.ready_state() != web_sys::WebSocket::OPEN {
                return Err("connection is not open".into());
            }
            ws.send_with_str(&queued.wire)
                .map_err(|_| "ws send failed".to_string())?;
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            self.tx
                .send(queued)
                .map_err(|_| "ws channel closed".to_string())?;
        }

        Ok(())
    }
}

pub(super) static WS_SENDER: GlobalSignal<Option<WsSender>> = Signal::global(|| None::<WsSender>);

pub(crate) static COMMAND_PROXY_STATUS: GlobalSignal<Option<auth::CommandProxyStatus>> =
    Signal::global(|| None);

pub(crate) static COMMAND_PROXY_MESSAGE: GlobalSignal<Option<String>> = Signal::global(|| None);

pub(crate) static COMMAND_SEND_ERROR: GlobalSignal<Option<String>> = Signal::global(|| None);

#[cfg(test)]
mod dashboard_customization_tests {
    use super::*;

    #[test]
    fn media_tabs_roundtrip_and_customization_hides_optional_tools() {
        let layout: LayoutConfig =
            serde_json::from_str(include_str!("../../docs/api-examples/layout.minimal.json"))
                .unwrap();
        for tab in [MainTab::VoiceChat, MainTab::Media, MainTab::StreamManager] {
            assert!(_main_tab_from_str(_main_tab_to_str(tab)) == tab);
        }
        let customization = DashboardCustomization {
            order: vec!["my-dashboard".into(), "mission".into()],
            hidden: vec!["crew-voice".into(), "media".into(), "state".into()],
            ..Default::default()
        };
        let tabs = _configured_main_tabs(&layout, false, None, &customization);
        assert!(tabs[0] == MainTab::State);
        assert!(tabs[1] == MainTab::Mission);
        assert!(!tabs.contains(&MainTab::VoiceChat));
        assert!(!tabs.contains(&MainTab::Media));
        let editor_tabs = _ordered_available_main_tabs(&layout, false, None, &customization);
        assert!(editor_tabs[0] == MainTab::State);
        assert!(editor_tabs[1] == MainTab::Mission);
        assert!(
            !editor_tabs.contains(&MainTab::Media),
            "Customization cannot grant camera permissions"
        );
    }

    #[test]
    fn fresh_layouts_start_small_and_saved_layouts_keep_their_pages() {
        let fresh = DashboardCustomization::default();
        for tab in [
            MainTab::State,
            MainTab::Actions,
            MainTab::Data,
            MainTab::Map,
        ] {
            assert!(fresh.is_primary(tab) && !fresh.is_hidden(tab));
        }
        for tab in [MainTab::Checklists, MainTab::Warnings, MainTab::Mission] {
            assert!(
                !fresh.is_primary(tab) && !fresh.is_hidden(tab),
                "{} is under More",
                _main_tab_to_str(tab)
            );
        }
        for tab in [
            MainTab::RawStreams,
            MainTab::NetworkTopology,
            MainTab::Detailed,
            MainTab::LiveDiagrams,
        ] {
            assert!(fresh.is_hidden(tab), "{} starts off", _main_tab_to_str(tab));
        }
        // A layout saved before this change has no version: nothing new is hidden.
        let legacy: DashboardCustomization =
            serde_json::from_str(r#"{"order":["map","state"],"hidden":["errors"]}"#).unwrap();
        assert_eq!(legacy.version, 0);
        assert!(
            !legacy.is_hidden(MainTab::RawStreams) && !legacy.is_hidden(MainTab::NetworkTopology)
        );
        assert!(legacy.is_hidden(MainTab::Errors));
        assert!(legacy.is_primary(MainTab::Map) && !legacy.is_primary(MainTab::Checklists));
        // Turning an off-by-default page on sticks.
        let mut next = fresh.clone();
        next.show(MainTab::RawStreams);
        assert!(!next.is_hidden(MainTab::RawStreams));
        let roundtrip: DashboardCustomization =
            serde_json::from_str(&serde_json::to_string(&next).unwrap()).unwrap();
        assert_eq!(roundtrip, next);
        // The dashboard can never be hidden or leave the top bar.
        let odd = DashboardCustomization {
            hidden: vec!["state".into()],
            primary: vec!["map".into()],
            ..Default::default()
        };
        assert!(!odd.is_hidden(MainTab::State) && odd.is_primary(MainTab::State));
    }
}

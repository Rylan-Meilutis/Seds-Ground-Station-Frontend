//! Session, pairing, proxy and login DTOs.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StationPeer {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StationPairing {
    pub installation_id: String,
    pub station_id: String,
    pub verify_key: String,
    pub peers: Vec<StationPeer>,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn configure_browser_discovery(pairing: Option<&StationPairing>) {
    let _ = js_sys::eval(include_str!("../../static/station_discovery.js"));
    if let Some(pairing) = pairing {
        if let Ok(json) = serde_json::to_string(pairing) {
            let _ = js_sys::eval(&format!("window.GS26StationDiscovery.configure({json})"));
        }
    } else {
        let _ = js_sys::eval(
            "window.GS26StationDiscovery.stop();localStorage.removeItem('gs26-paired-station-discovery')",
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CommandProxyRequest {
    pub request_id: String,
    pub operation: String,
    pub phase: String,
    #[serde(default)]
    pub primary_accepted: bool,
    #[serde(default)]
    pub device_confirmed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CommandProxyStatus {
    #[serde(default)]
    pub supported: bool,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub available: bool,
    pub primary_mode: Option<serde_json::Value>,
    #[serde(default)]
    pub supported_commands: Vec<String>,
    pub pending: Option<CommandProxyRequest>,
    pub last: Option<CommandProxyRequest>,
    #[serde(default)]
    pub reason: String,
    /// RRLS takeover: the primary is out of range; these AV-bay commands go to
    /// this RRLS's own command endpoint, not the proxy.
    #[serde(default)]
    pub takeover: bool,
    #[serde(default)]
    pub takeover_commands: Vec<String>,
}

pub fn update_command_proxy(status: Option<CommandProxyStatus>) {
    if let Ok(mut current) = CURRENT_STATUS.lock() {
        current.command_proxy = status;
    }
}

pub fn is_local_station_command(cmd: &str) -> bool {
    // RadioModemCheck checks this station's own radio (/api/radio/modem/check
    // runs locally on RRLS too); it is never proxied to the primary.
    matches!(cmd, "ResetTClock" | "RadioModemCheck")
}

pub fn command_uses_primary_proxy(status: &SessionStatus, cmd: &str) -> bool {
    status.station_role.as_deref() == Some("rrls")
        && !is_local_station_command(cmd)
        && !rrls_takeover_command(status, cmd)
}

/// An RRLS holding a takeover sends this AV-bay command itself.
pub fn rrls_takeover_command(status: &SessionStatus, cmd: &str) -> bool {
    status.station_role.as_deref() == Some("rrls")
        && status.command_proxy.as_ref().is_some_and(|proxy| {
            proxy.takeover && proxy.takeover_commands.iter().any(|name| name == cmd)
        })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FlightForgeGrants {
    pub view_data: bool,
    pub run_simulations: bool,
    pub simulator_settings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SessionStatus {
    /// Set only on a live session response, before local role defaults are applied.
    #[serde(skip)]
    pub(crate) flightforge_grants: Option<FlightForgeGrants>,
    // Live authority is never restored from a persisted login/session cache.
    #[serde(default, skip_serializing)]
    pub command_proxy: Option<CommandProxyStatus>,
    #[serde(default)]
    pub operating_mode: Option<serde_json::Value>,
    #[serde(default)]
    pub station_name: Option<String>,
    #[serde(default)]
    pub station_role: Option<String>,
    #[serde(default)]
    pub station_pairing: Option<StationPairing>,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub authenticated: bool,
    pub username: Option<String>,
    #[serde(default)]
    pub permissions: Permissions,
    pub expires_at_ms: Option<i64>,
    #[serde(default)]
    pub anonymous: bool,
    pub session_type: Option<String>,
    #[serde(default)]
    pub allowed_commands: Vec<String>,
    #[serde(default)]
    pub can_view_calibration: Option<bool>,
    #[serde(default)]
    pub can_edit_calibration: Option<bool>,
    /// May edit the simulator's weather inputs (`simulator_settings`, or
    /// command permission, which implies it); never any command.
    #[serde(default)]
    pub can_edit_simulator_settings: Option<bool>,
}

impl SessionStatus {
    pub(super) fn with_station_grants(mut self) -> Self {
        self.flightforge_grants.get_or_insert(FlightForgeGrants {
            view_data: self.permissions.view_data,
            run_simulations: self.permissions.run_simulations == Some(true),
            simulator_settings: self.permissions.simulator_settings,
        });
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub session: SessionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAuthSession {
    pub token: String,
    pub session: SessionStatus,
    #[serde(default)]
    pub remember_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredAuthSessionEntry {
    pub(super) host_scope: String,
    pub(super) session: StoredAuthSession,
    pub(super) updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub(super) struct StoredAuthSessionStore {
    #[serde(default)]
    pub(super) entries: Vec<StoredAuthSessionEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct LoginChallengeRequest<'a> {
    pub(super) username: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct LoginChallengeResponse {
    pub(super) challenge_id: String,
    pub(super) algorithm: String,
    pub(super) iterations: u32,
    pub(super) salt_b64: String,
    pub(super) server_nonce_b64: String,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct LoginRequest<'a> {
    pub(super) username: &'a str,
    pub(super) challenge_id: &'a str,
    pub(super) client_nonce_b64: &'a str,
    pub(super) proof_b64: &'a str,
    pub(super) remember_me: bool,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug, Clone, Serialize)]
pub(super) struct AuthProofPayload<'a> {
    pub(super) username: &'a str,
    pub(super) challenge_id: &'a str,
    pub(super) server_nonce_b64: &'a str,
    pub(super) client_nonce_b64: &'a str,
    pub(super) remember_me: bool,
}

#[derive(Debug, Clone)]
pub(super) struct LoginRequestOwned {
    pub(super) challenge_id: String,
    pub(super) client_nonce_b64: String,
    pub(super) proof_b64: String,
}

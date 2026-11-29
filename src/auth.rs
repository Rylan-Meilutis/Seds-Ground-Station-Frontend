use crate::debug_log;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use once_cell::sync::Lazy;
use pbkdf2::pbkdf2_hmac_array;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::sync::Mutex;

#[cfg(not(target_arch = "wasm32"))]
const AUTH_HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

#[path = "auth_request_identity.rs"]
mod request_identity;
pub(crate) use request_identity::Identity as RequestIdentity;
static REQUEST_REVISION: request_identity::Revision = request_identity::Revision::new();

static CURRENT_SESSION: Lazy<Mutex<Option<StoredAuthSession>>> = Lazy::new(|| Mutex::new(None));
static CURRENT_STATUS: Lazy<Mutex<SessionStatus>> =
    Lazy::new(|| Mutex::new(SessionStatus::default()));
static CURRENT_HOST_SCOPE: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const AUTH_STORAGE_KEY: &str = "auth_session_v1";
const AUTH_STORAGE_LIMIT: usize = 20;

/// Every permission flag is declared once; `Permissions::all()` and
/// `PERMISSION_NAMES` are generated from the same list, so an administrator
/// session can never be shown as missing a flag added later.
macro_rules! permission_set {
    ($($field:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
        pub struct Permissions {
            $(#[serde(default)] pub $field: bool,)+
        }
        impl Permissions {
            /// Every permission granted: what an application administrator holds.
            pub const fn all() -> Self {
                Self { $($field: true,)+ }
            }
        }
        #[cfg_attr(not(test), allow(dead_code))]
        pub const PERMISSION_NAMES: &[&str] = &[$(stringify!($field),)+];
    };
}
permission_set! {
    view_data,
    send_commands,
    set_system_time,
    voice_transmit,
    camera_publish,
    sign_checklists,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StationPeer {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub urls: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StationPairing {
    pub installation_id: String,
    pub station_id: String,
    pub verify_key: String,
    pub peers: Vec<StationPeer>,
}

#[cfg(target_arch = "wasm32")]
fn configure_browser_discovery(pairing: Option<&StationPairing>) {
    let _ = js_sys::eval(include_str!("../static/station_discovery.js"));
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionStatus {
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
struct StoredAuthSessionEntry {
    host_scope: String,
    session: StoredAuthSession,
    updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredAuthSessionStore {
    #[serde(default)]
    entries: Vec<StoredAuthSessionEntry>,
}

#[derive(Debug, Clone, Serialize)]
struct LoginChallengeRequest<'a> {
    username: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LoginChallengeResponse {
    challenge_id: String,
    algorithm: String,
    iterations: u32,
    salt_b64: String,
    server_nonce_b64: String,
}

#[derive(Debug, Clone, Serialize)]
struct LoginRequest<'a> {
    username: &'a str,
    challenge_id: &'a str,
    client_nonce_b64: &'a str,
    proof_b64: &'a str,
    remember_me: bool,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug, Clone, Serialize)]
struct AuthProofPayload<'a> {
    username: &'a str,
    challenge_id: &'a str,
    server_nonce_b64: &'a str,
    client_nonce_b64: &'a str,
    remember_me: bool,
}

#[derive(Debug, Clone)]
struct LoginRequestOwned {
    challenge_id: String,
    client_nonce_b64: String,
    proof_b64: String,
}

pub fn init_from_storage(base: &str) {
    let host_scope = host_scope_for_base(base);
    // Rendering the same connection must not restore an older saved login over
    // a fresh session or clear the connected station's identity.
    if CURRENT_HOST_SCOPE.lock().ok().as_deref() == Some(&Some(host_scope.clone())) {
        return;
    }
    let restored = read_storage_session(&host_scope);
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        REQUEST_REVISION.invalidate();
        *slot = restored.clone();
    }
    if let Ok(mut status) = CURRENT_STATUS.lock() {
        *status = restored.map(|session| session.session).unwrap_or_default();
    }
    if let Ok(mut current_host) = CURRENT_HOST_SCOPE.lock() {
        *current_host = Some(host_scope);
    }
}

pub fn current_session() -> Option<StoredAuthSession> {
    CURRENT_SESSION.lock().ok().and_then(|slot| slot.clone())
}

pub fn current_token() -> Option<String> {
    current_session().map(|session| session.token)
}

/// Capture a credential/revision pair under its actual mutation owner.
pub(crate) fn request_identity() -> Option<RequestIdentity> {
    let session = CURRENT_SESSION.lock().ok()?;
    REQUEST_REVISION.capture(session.as_ref().map(|session| session.token.clone()))
}
pub(crate) fn request_identity_is_current(identity: &RequestIdentity) -> bool {
    let Ok(session) = CURRENT_SESSION.lock() else {
        return false;
    };
    REQUEST_REVISION.matches(
        identity,
        session.as_ref().map(|session| session.token.as_str()),
    )
}
fn authority_changed(before: &SessionStatus, after: &SessionStatus) -> bool {
    before.authenticated != after.authenticated
        || before.anonymous != after.anonymous
        || before.username != after.username
        || before.roles != after.roles
        || before.permissions != after.permissions
        || before.session_type != after.session_type
        || before.expires_at_ms != after.expires_at_ms
        || before.station_role != after.station_role
        || before.allowed_commands != after.allowed_commands
        || before.can_view_calibration != after.can_view_calibration
        || before.can_edit_calibration != after.can_edit_calibration
}

impl SessionStatus {
    fn signed_in_admin(&self) -> bool {
        self.authenticated && !self.anonymous && self.roles.iter().any(|role| role == "admin")
    }
    /// A signed-in administrator always holds every permission, whatever an
    /// older backend or a saved session reported. Station-level admission
    /// (such as the RRLS primary proxy) is still checked separately.
    pub fn with_role_authority(mut self) -> Self {
        if self.signed_in_admin() {
            self.permissions = Permissions::all();
            self.allowed_commands.clear();
            self.can_view_calibration = Some(true);
            self.can_edit_calibration = Some(true);
        }
        self
    }
}

pub fn current_status() -> SessionStatus {
    CURRENT_STATUS
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default()
        .with_role_authority()
}

pub fn station_app_name() -> &'static str {
    if current_status().station_role.as_deref() == Some("rrls") {
        "RRLS"
    } else {
        crate::app::APP_DISPLAY_NAME
    }
}

/// The station's own name from `GET /api/auth/session` `station_name`, else
/// the role's default.
pub fn station_name() -> String {
    station_name_of(&current_status())
}

/// [`station_name`] for a given session status.
pub fn station_name_of(status: &SessionStatus) -> String {
    if let Some(name) = status
        .station_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return name.chars().take(64).collect();
    }
    match status.station_role.as_deref() {
        Some("rrls") => "RRLS".into(),
        _ => "GroundStation".into(),
    }
}

pub fn is_admin() -> bool {
    let status = current_status();
    status.authenticated && !status.anonymous && status.roles.iter().any(|role| role == "admin")
}

pub(crate) static RRLS_CLOCK_RESET_SUPPORTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn can_send_command(cmd: &str) -> bool {
    can_send_command_for_status(&current_status(), cmd)
}

/// On the RRLS, why the primary command link refuses `cmd` (None when it
/// would carry it), so a link problem is not reported as an account refusal.
pub fn primary_proxy_unavailable_reason(cmd: &str) -> Option<String> {
    let status = current_status();
    if !command_uses_primary_proxy(&status, cmd) {
        return None;
    }
    match status.command_proxy.as_ref() {
        Some(proxy)
            if proxy.supported
                && proxy.paired
                && proxy.connected
                && proxy.available
                && proxy.supported_commands.iter().any(|name| name == cmd) =>
        {
            None
        }
        Some(proxy) if proxy.supported && proxy.paired && proxy.connected && proxy.available => {
            Some("The primary ground station does not offer this command".into())
        }
        Some(proxy) if !proxy.reason.trim().is_empty() => {
            Some(format!("Primary GS link not ready: {}", proxy.reason))
        }
        _ => Some("Primary GS link not ready".into()),
    }
}

fn can_send_command_for_status(status: &SessionStatus, cmd: &str) -> bool {
    if command_uses_primary_proxy(status, cmd)
        && !status.command_proxy.as_ref().is_some_and(|proxy| {
            proxy.supported
                && proxy.paired
                && proxy.connected
                && proxy.available
                && proxy.supported_commands.iter().any(|name| name == cmd)
        })
    {
        return false;
    }
    if status.station_role.as_deref() == Some("rrls")
        && cmd == "ResetTClock"
        && !RRLS_CLOCK_RESET_SUPPORTED.load(std::sync::atomic::Ordering::Relaxed)
    {
        return false;
    }
    if status.roles.iter().any(|role| role == "admin") {
        return true;
    }
    if !status.permissions.send_commands {
        return false;
    }
    let permission = match cmd {
        "NitrogenClose" => "Nitrogen",
        "NitrousClose" => "Nitrous",
        _ => cmd,
    };
    status.allowed_commands.is_empty()
        || status
            .allowed_commands
            .iter()
            .any(|item| item == permission)
}

pub fn can_view_data() -> bool {
    is_admin() || current_status().permissions.view_data
}

pub fn can_view_actions() -> bool {
    is_admin() || current_status().permissions.send_commands
}

pub fn can_view_calibration() -> bool {
    is_admin() || current_status().can_view_calibration.unwrap_or(false)
}

pub fn can_edit_calibration() -> bool {
    is_admin() || current_status().can_edit_calibration.unwrap_or(false)
}

#[allow(dead_code)]
pub fn can_manage_stream() -> bool {
    let status = current_status();
    if status.roles.iter().any(|r| r == "stream_viewer")
        && !status
            .roles
            .iter()
            .any(|r| r == "stream_admin" || r == "admin")
    {
        return false;
    }
    status.authenticated
        && (status
            .roles
            .iter()
            .any(|r| r == "stream_master" || r == "stream_admin" || r == "admin")
            || status
                .allowed_commands
                .iter()
                .any(|command| command == "StreamControl"))
}

fn camera_permission(status: &SessionStatus) -> bool {
    status.authenticated
        && !status.anonymous
        && (status.roles.iter().any(|r| r == "admin")
            || (status.permissions.view_data && status.permissions.camera_publish))
}
fn voice_permission(status: &SessionStatus) -> bool {
    status.authenticated
        && !status.anonymous
        && (status.roles.iter().any(|r| r == "admin")
            || (status.permissions.view_data && status.permissions.voice_transmit))
}
pub fn can_publish_camera() -> bool {
    camera_permission(&current_status())
}
pub fn can_join_voice() -> bool {
    voice_permission(&current_status())
}

/// Serializes unit tests that change the process-wide station identity: the
/// signed-in session (with its request revision) and the persisted station
/// address. Request owners capture both and refuse to send once either moves,
/// so two such tests running on parallel test threads cancel each other's
/// requests or send them to each other's fixture servers. The first call on a
/// test thread takes the lock and keeps it in thread-local storage until that
/// thread ends (libtest runs each test on its own thread, so this also
/// releases it after a panic); later calls on the same thread are no-ops.
#[cfg(test)]
pub(crate) fn hold_station_identity_for_test() {
    use std::cell::RefCell;
    use std::sync::MutexGuard;
    static STATION_IDENTITY: Mutex<()> = Mutex::new(());
    thread_local! {
        static HELD: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
    }
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if held.is_none() {
            *held = Some(
                STATION_IDENTITY
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
        }
    });
}

pub fn set_current_session(session: StoredAuthSession) {
    let host_scope = current_host_scope();
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        REQUEST_REVISION.invalidate();
        *slot = Some(session.clone());
    }
    if let Ok(mut status) = CURRENT_STATUS.lock() {
        *status = session.session.clone();
    }
    if session.remember_me && !host_scope.is_empty() {
        write_storage_session(&host_scope, Some(&session));
    } else {
        clear_storage_session_for_host(&host_scope);
    }
}

#[allow(dead_code)]
pub fn set_logged_out_status(status: SessionStatus) {
    let host_scope = current_host_scope();
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        REQUEST_REVISION.invalidate();
        *slot = None;
    }
    if let Ok(mut current) = CURRENT_STATUS.lock() {
        *current = status;
    }
    clear_storage_session_for_host(&host_scope);
}

pub fn clear_current_session() {
    let old_token = current_token();
    let host_scope = current_host_scope();
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        REQUEST_REVISION.invalidate();
        *slot = None;
    }
    if let Ok(mut status) = CURRENT_STATUS.lock() {
        *status = SessionStatus {
            station_name: status.station_name.clone(),
            station_role: status.station_role.clone(),
            station_pairing: status.station_pairing.clone(),
            ..SessionStatus::default()
        };
    }
    clear_storage_session_for_host(&host_scope);
    if let Some(token) = old_token.filter(|t| t.starts_with("paired1.")) {
        #[cfg(not(target_arch = "wasm32"))]
        let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
            Ok(lock) => lock,
            Err(error) => {
                crate::native_storage::report_error("lock remembered sessions", &error);
                return;
            }
        };
        let mut store = read_storage_store();
        store.entries.retain(|entry| entry.session.token != token);
        write_storage_store(&store);
    }
}

pub fn clear_all_stored_sessions() {
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        REQUEST_REVISION.invalidate();
        *slot = None;
    }
    if let Ok(mut status) = CURRENT_STATUS.lock() {
        *status = SessionStatus::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return;
        }
    };
    write_storage_store(&StoredAuthSessionStore::default());
}

pub async fn fetch_session_status(
    base: &str,
    skip_tls_verify: bool,
) -> Result<SessionStatus, String> {
    let url = build_url(base, "/api/auth/session")?;
    let had_token = current_token().is_some();
    let text = match auth_request_get(&url, skip_tls_verify, true, true).await {
        // The saved token was rejected (401 cleared it): ask again without it so
        // the app falls back to guest access or the sign-in page instead of
        // retrying every request with a dead token.
        Err(_) if had_token && current_token().is_none() => {
            debug_log::append("[auth] saved session rejected; checking again without it");
            auth_request_get(&url, skip_tls_verify, false, false).await?
        }
        result => result?,
    };
    let status = serde_json::from_str::<SessionStatus>(&text)
        .map_err(|e| format!("invalid auth JSON: {e}"))?
        .with_role_authority();
    #[cfg(target_arch = "wasm32")]
    configure_browser_discovery(status.station_pairing.as_ref());
    if let Ok(mut session_slot) = CURRENT_SESSION.lock() {
        if let Ok(mut current) = CURRENT_STATUS.lock() {
            if authority_changed(&current, &status) {
                REQUEST_REVISION.invalidate();
            }
            *current = status.clone();
        }
        if let Some(session) = session_slot.as_mut() {
            session.session = status.clone();
            if session.remember_me {
                let host_scope = current_host_scope();
                if !host_scope.is_empty() {
                    write_storage_session(&host_scope, Some(session));
                }
            }
        }
    }
    Ok(status)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_native_http_client(
    skip_tls_verify: bool,
    connect_timeout: std::time::Duration,
    timeout: std::time::Duration,
) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(skip_tls_verify)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .http1_only()
        .build()
        .map_err(|e| format_native_auth_error(&format!("{e:?}"), skip_tls_verify))
}

#[cfg(not(target_arch = "wasm32"))]
fn build_native_auth_client(skip_tls_verify: bool) -> Result<reqwest::Client, String> {
    build_native_http_client(skip_tls_verify, AUTH_HTTP_TIMEOUT, AUTH_HTTP_TIMEOUT)
}

#[cfg(not(target_arch = "wasm32"))]
fn format_native_auth_error(raw: &str, skip_tls_verify: bool) -> String {
    let lower = raw.to_ascii_lowercase();
    let tls_like = lower.contains("certificate")
        || lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("unknown issuer")
        || lower.contains("self signed")
        || lower.contains("invalid peer certificate");

    if tls_like {
        if skip_tls_verify {
            format!("SSL/TLS connection failed even with certificate verification disabled.\n{raw}")
        } else {
            format!(
                "SSL/TLS certificate verification failed.\nEnable 'Skip SSL verification' for this Ground Station if you trust the certificate.\n{raw}"
            )
        }
    } else if lower.contains("timed out") {
        format!("Ground Station session check timed out.\n{raw}")
    } else {
        raw.to_string()
    }
}

fn body_looks_like_html(body: &str) -> bool {
    let trimmed = body.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.contains("<body")
        || lower.contains("<script")
}

fn compact_error_body(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() || body_looks_like_html(trimmed) {
        return None;
    }

    let single_line = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.is_empty() {
        return None;
    }

    const MAX_LEN: usize = 180;
    if single_line.len() > MAX_LEN {
        Some(format!("{}...", &single_line[..MAX_LEN]))
    } else {
        Some(single_line)
    }
}

#[cfg(target_arch = "wasm32")]
fn format_http_error(status: u16, body: &str) -> String {
    let label = match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    };
    let headline = if label.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status} {label}")
    };

    if let Some(details) = compact_error_body(body) {
        format!("{headline}\n{details}")
    } else {
        format!(
            "{headline}\nThe Ground Station returned an error page instead of the expected API response."
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn format_http_error(status: reqwest::StatusCode, body: &str) -> String {
    let headline = match status.canonical_reason() {
        Some(reason) => format!("HTTP {} {reason}", status.as_u16()),
        None => format!("HTTP {}", status.as_u16()),
    };

    if let Some(details) = compact_error_body(body) {
        format!("{headline}\n{details}")
    } else {
        format!(
            "{headline}\nThe Ground Station returned an error page instead of the expected API response."
        )
    }
}

#[allow(dead_code)]
pub async fn fetch_logged_out_session_status(
    base: &str,
    skip_tls_verify: bool,
) -> Result<SessionStatus, String> {
    let url = build_url(base, "/api/auth/session")?;
    let text = auth_request_get(&url, skip_tls_verify, false, false).await?;
    serde_json::from_str::<SessionStatus>(&text).map_err(|e| format!("invalid auth JSON: {e}"))
}

pub async fn login(
    base: &str,
    skip_tls_verify: bool,
    username: &str,
    password: &str,
    remember_me: bool,
) -> Result<StoredAuthSession, String> {
    let challenge_url = build_url(base, "/api/auth/challenge")?;
    let challenge_body =
        serde_json::to_string(&LoginChallengeRequest { username }).map_err(|e| e.to_string())?;
    let challenge_text =
        auth_request_post_json(&challenge_url, &challenge_body, skip_tls_verify).await?;
    let challenge = serde_json::from_str::<LoginChallengeResponse>(&challenge_text)
        .map_err(|e| format!("invalid auth challenge JSON: {e}"))?;

    let proof_request = build_login_request(&challenge, username, password, remember_me).await?;

    let url = build_url(base, "/api/auth/login")?;
    let body = serde_json::to_string(&LoginRequest {
        username,
        challenge_id: &proof_request.challenge_id,
        client_nonce_b64: &proof_request.client_nonce_b64,
        proof_b64: &proof_request.proof_b64,
        remember_me,
    })
    .map_err(|e| e.to_string())?;
    let text = auth_request_post_json(&url, &body, skip_tls_verify).await?;
    let response = serde_json::from_str::<LoginResponse>(&text)
        .map_err(|e| format!("invalid auth JSON: {e}"))?;
    if let Ok(mut current_host) = CURRENT_HOST_SCOPE.lock() {
        *current_host = Some(host_scope_for_base(base));
    }
    let stored = StoredAuthSession {
        token: response.token,
        session: response.session,
        remember_me,
    };
    set_current_session(stored.clone());
    debug_log::append("[auth] login succeeded");
    Ok(stored)
}

fn normalize_username(username: &str) -> String {
    username.trim().to_ascii_lowercase()
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn auth_proof_message(
    username_normalized: &str,
    challenge_id: &str,
    server_nonce_b64: &str,
    client_nonce_b64: &str,
    remember_me: bool,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&AuthProofPayload {
        username: username_normalized,
        challenge_id,
        server_nonce_b64,
        client_nonce_b64,
        remember_me,
    })
    .map_err(|e| e.to_string())
}

async fn build_login_request(
    challenge: &LoginChallengeResponse,
    username: &str,
    password: &str,
    remember_me: bool,
) -> Result<LoginRequestOwned, String> {
    if challenge.algorithm != "pbkdf2_sha256" {
        return Err("unsupported password hash algorithm".to_string());
    }

    let salt = B64
        .decode(challenge.salt_b64.as_bytes())
        .map_err(|e| e.to_string())?;
    let verifier: [u8; 32] =
        pbkdf2_hmac_array::<Sha256, 32>(password.as_bytes(), &salt, challenge.iterations.max(1));
    let mut client_nonce = [0u8; 32];
    getrandom::fill(&mut client_nonce)
        .map_err(|e| format!("secure random generation failed: {e}"))?;
    let client_nonce_b64 = URL_SAFE_NO_PAD.encode(client_nonce);
    let username_normalized = normalize_username(username);
    let message = auth_proof_message(
        &username_normalized,
        &challenge.challenge_id,
        &challenge.server_nonce_b64,
        &client_nonce_b64,
        remember_me,
    )?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&verifier)
        .map_err(|_| "failed to initialize login proof hmac".to_string())?;
    mac.update(&message);
    let proof_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

    Ok(LoginRequestOwned {
        challenge_id: challenge.challenge_id.clone(),
        client_nonce_b64,
        proof_b64,
    })
}

pub async fn logout(base: &str, skip_tls_verify: bool) -> Result<(), String> {
    let url = build_url(base, "/api/auth/logout")?;
    let _ = auth_request_post_empty(&url, skip_tls_verify).await;
    clear_current_session();
    debug_log::append("[auth] logout completed");
    Ok(())
}

/// A local station (demo, replay file) answers its own session routes.
fn local_auth(method: &str, url: &str, body: Option<&str>) -> Option<Result<String, String>> {
    let reply = crate::telemetry_dashboard::station_link::request_url(
        method,
        url,
        body.map(str::as_bytes),
    )?;
    Some(if reply.ok() {
        Ok(reply.text())
    } else {
        Err(format!("HTTP {}: {}", reply.status, reply.text()))
    })
}

#[cfg(target_arch = "wasm32")]
async fn auth_request_get(
    url: &str,
    _skip_tls_verify: bool,
    include_token: bool,
    clear_on_unauthorized: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("GET", url, None) {
        return result;
    }
    use gloo_net::http::Request;

    let mut request = Request::get(url);
    if include_token && let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if clear_on_unauthorized && status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
async fn auth_request_get(
    url: &str,
    skip_tls_verify: bool,
    include_token: bool,
    clear_on_unauthorized: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("GET", url, None) {
        return result;
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client.get(url.to_string());
    if include_token && let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if clear_on_unauthorized && status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(target_arch = "wasm32")]
async fn auth_request_post_json(
    url: &str,
    body: &str,
    _skip_tls_verify: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("POST", url, Some(body)) {
        return result;
    }
    use gloo_net::http::Request;

    let mut request = Request::post(url).header("Content-Type", "application/json");
    if let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request
        .body(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
async fn auth_request_post_json(
    url: &str,
    body: &str,
    skip_tls_verify: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("POST", url, Some(body)) {
        return result;
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client
        .post(url.to_string())
        .header("Content-Type", "application/json")
        .body(body.to_string());
    if let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(target_arch = "wasm32")]
async fn auth_request_post_empty(url: &str, _skip_tls_verify: bool) -> Result<(), String> {
    if let Some(result) = local_auth("POST", url, None) {
        return result.map(|_| ());
    }
    use gloo_net::http::Request;

    let mut request = Request::post(url);
    if let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
async fn auth_request_post_empty(url: &str, skip_tls_verify: bool) -> Result<(), String> {
    if let Some(result) = local_auth("POST", url, None) {
        return result.map(|_| ());
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client.post(url.to_string());
    if let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(())
}

fn build_url(base: &str, path: &str) -> Result<String, String> {
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let base = base.trim().trim_end_matches('/').to_string();
    if !base.is_empty() {
        return Ok(format!("{base}{path}"));
    }

    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window().ok_or("no window".to_string())?;
        let origin = window
            .location()
            .origin()
            .map_err(|_| "failed to read window origin".to_string())?;
        Ok(format!("{origin}{path}"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(format!("http://localhost:3000{path}"))
    }
}

#[cfg(target_arch = "wasm32")]
fn read_storage_store() -> StoredAuthSessionStore {
    let raw = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(AUTH_STORAGE_KEY).ok().flatten());
    parse_storage_store(raw.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_storage_store() -> StoredAuthSessionStore {
    let path = auth_storage_path();
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => Some(raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            crate::native_storage::report_error("read remembered sessions", &error);
            None
        }
    };
    parse_storage_store(raw.as_deref())
}

#[cfg(target_arch = "wasm32")]
fn write_storage_store(store: &StoredAuthSessionStore) {
    if let Some(window) = web_sys::window()
        && let Ok(Some(storage)) = window.local_storage()
    {
        if store.entries.is_empty() {
            let _ = storage.remove_item(AUTH_STORAGE_KEY);
        } else if let Ok(raw) = serde_json::to_string(store) {
            let _ = storage.set_item(AUTH_STORAGE_KEY, &raw);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_storage_store(store: &StoredAuthSessionStore) {
    let path = auth_storage_path();
    let result = if store.entries.is_empty() {
        crate::native_storage::remove_durable(&path)
    } else {
        serde_json::to_vec_pretty(store)
            .map_err(std::io::Error::other)
            .and_then(|raw| crate::native_storage::atomic_write(&path, &raw))
    };
    if let Err(error) = result {
        crate::native_storage::report_error("save remembered sessions", &error);
    }
}

fn read_storage_session(host_scope: &str) -> Option<StoredAuthSession> {
    if host_scope.is_empty() {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return None;
        }
    };
    let mut store = read_storage_store();
    if let Some(entry) = store
        .entries
        .iter_mut()
        .find(|entry| entry.host_scope == host_scope)
    {
        entry.updated_at_ms = now_ms();
        let session = entry.session.clone();
        prune_store(&mut store);
        write_storage_store(&store);
        return Some(session);
    }
    if let Some(entry) = store
        .entries
        .iter_mut()
        .find(|entry| entry.host_scope.is_empty())
    {
        entry.host_scope = host_scope.to_string();
        entry.updated_at_ms = now_ms();
        let session = entry.session.clone();
        prune_store(&mut store);
        write_storage_store(&store);
        return Some(session);
    }
    None
}

fn write_storage_session(host_scope: &str, session: Option<&StoredAuthSession>) {
    if host_scope.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return;
        }
    };
    let mut store = read_storage_store();
    store.entries.retain(|entry| entry.host_scope != host_scope);
    if let Some(session) = session {
        store.entries.push(StoredAuthSessionEntry {
            host_scope: host_scope.to_string(),
            session: session.clone(),
            updated_at_ms: now_ms(),
        });
    }
    prune_store(&mut store);
    write_storage_store(&store);
}

fn clear_storage_session_for_host(host_scope: &str) {
    if host_scope.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return;
        }
    };
    let mut store = read_storage_store();
    let original_len = store.entries.len();
    store.entries.retain(|entry| entry.host_scope != host_scope);
    if store.entries.len() != original_len {
        write_storage_store(&store);
    }
}

fn prune_store(store: &mut StoredAuthSessionStore) {
    store.entries.sort_by_key(|entry| entry.updated_at_ms);
    if store.entries.len() > AUTH_STORAGE_LIMIT {
        let drop_count = store.entries.len() - AUTH_STORAGE_LIMIT;
        store.entries.drain(0..drop_count);
    }
}

fn parse_storage_store(raw: Option<&str>) -> StoredAuthSessionStore {
    let Some(raw) = raw else {
        return StoredAuthSessionStore::default();
    };
    serde_json::from_str::<StoredAuthSessionStore>(raw)
        .or_else(|_| {
            serde_json::from_str::<StoredAuthSession>(raw).map(|session| StoredAuthSessionStore {
                entries: vec![StoredAuthSessionEntry {
                    host_scope: String::new(),
                    session,
                    updated_at_ms: now_ms(),
                }],
            })
        })
        .unwrap_or_default()
}

fn current_host_scope() -> String {
    CURRENT_HOST_SCOPE
        .lock()
        .ok()
        .and_then(|scope| scope.clone())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn host_scope_for_base(base: &str) -> String {
    let mut scope = base.trim().trim_end_matches('/').to_ascii_lowercase();
    if scope.is_empty()
        && let Some(window) = web_sys::window()
        && let Ok(origin) = window.location().origin()
    {
        scope = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    }
    scope
}

#[cfg(not(target_arch = "wasm32"))]
fn host_scope_for_base(base: &str) -> String {
    base.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now().max(0.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn auth_storage_path() -> std::path::PathBuf {
    auth_storage_dir().join("auth_session.json")
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
fn auth_storage_dir() -> std::path::PathBuf {
    crate::native_storage::android_files_dir()
        .map(|path| path.join("gs26"))
        .unwrap_or_else(fallback_auth_storage_dir)
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
fn auth_storage_dir() -> std::path::PathBuf {
    fallback_auth_storage_dir()
}

#[cfg(not(target_arch = "wasm32"))]
fn fallback_auth_storage_dir() -> std::path::PathBuf {
    crate::native_storage::fallback_data_dir().join("gs26")
}

#[cfg(test)]
mod media_permission_tests {
    use super::*;
    #[test]
    fn publishing_voice_and_management_are_independent() {
        let mut status = SessionStatus {
            authenticated: true,
            permissions: Permissions {
                view_data: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!camera_permission(&status));
        assert!(!voice_permission(&status));
        status.roles = vec!["stream_master".into()];
        assert!(!camera_permission(&status));
        assert!(!voice_permission(&status));
        status.roles.clear();
        status.permissions.camera_publish = true;
        assert!(camera_permission(&status));
        assert!(!voice_permission(&status));
        status.permissions.voice_transmit = true;
        assert!(voice_permission(&status));
        status.anonymous = true;
        assert!(!voice_permission(&status));
        assert!(!camera_permission(&status));
    }
}

#[cfg(test)]
mod recovery_command_permissions {
    use super::*;
    #[test]
    fn recovery_admin_cannot_run_live_outputs() {
        let mut status = SessionStatus {
            roles: vec!["admin".into()],
            station_role: Some("rrls".into()),
            ..SessionStatus::default()
        };
        for cmd in [
            "Pilot",
            "Nitrogen",
            "NitrogenClose",
            "NitrousClose",
            "DeployChutes",
            "ResetFlightState",
            "ResetTClock",
            "Abort",
        ] {
            assert!(!can_send_command_for_status(&status, cmd), "{cmd}");
        }
        status.station_role = Some("primary".into());
        assert!(can_send_command_for_status(&status, "Pilot"));
    }
}

#[cfg(test)]
mod primary_proxy_permissions {
    use super::*;
    #[test]
    fn signed_catalog_does_not_bypass_local_permission_or_availability() {
        let mut status = SessionStatus {
            station_role: Some("rrls".into()),
            permissions: Permissions {
                send_commands: true,
                ..Default::default()
            },
            allowed_commands: vec!["Pilot".into()],
            command_proxy: Some(CommandProxyStatus {
                supported: true,
                paired: true,
                connected: true,
                available: true,
                supported_commands: vec!["Pilot".into(), "Launch".into()],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(can_send_command_for_status(&status, "Pilot"));
        assert!(!can_send_command_for_status(&status, "Launch"));
        assert!(!can_send_command_for_status(&status, "ResetFlightState"));
        status.command_proxy.as_mut().unwrap().available = false;
        assert!(!can_send_command_for_status(&status, "Pilot"));
        status.roles = vec!["admin".into()];
        assert!(!can_send_command_for_status(&status, "Pilot"));
        status.command_proxy = None;
        assert!(!can_send_command_for_status(&status, "Pilot"));
        assert!(can_send_command_for_status(&status, "RadioModemCheck"));
    }
    #[test]
    fn rrls_takeover_sends_only_listed_av_bay_commands_itself() {
        // Primary out of range: no proxy available, but the RRLS holds a takeover.
        let mut status = SessionStatus {
            station_role: Some("rrls".into()),
            roles: vec!["admin".into()],
            command_proxy: Some(CommandProxyStatus {
                supported: true,
                paired: true,
                takeover: true,
                takeover_commands: vec!["DeployParachute".into()],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(!command_uses_primary_proxy(&status, "DeployParachute"));
        assert!(can_send_command_for_status(&status, "DeployParachute"));
        // Fill and launch controls still need the primary.
        assert!(command_uses_primary_proxy(&status, "Nitrous"));
        assert!(!can_send_command_for_status(&status, "Nitrous"));
        status.command_proxy.as_mut().unwrap().takeover = false;
        assert!(command_uses_primary_proxy(&status, "DeployParachute"));
        assert!(!can_send_command_for_status(&status, "DeployParachute"));
    }
    #[test]
    fn legacy_session_without_proxy_does_not_gain_hardware_authority() {
        let status: SessionStatus =
            serde_json::from_value(serde_json::json!({"station_role":"rrls","roles":["admin"]}))
                .unwrap();
        assert!(status.command_proxy.is_none());
        assert!(!can_send_command_for_status(&status, "Launch"));
        assert!(!command_uses_primary_proxy(&status, "ResetTClock"));
    }
}

#[cfg(test)]
mod admin_authority_tests {
    use super::*;
    fn admin(permissions: Permissions) -> SessionStatus {
        SessionStatus {
            authenticated: true,
            roles: vec!["admin".into()],
            permissions,
            allowed_commands: vec!["Pilot".into()],
            can_view_calibration: Some(false),
            can_edit_calibration: None,
            ..Default::default()
        }
    }
    #[test]
    fn permission_names_cover_every_serialized_flag() {
        let value = serde_json::to_value(Permissions::default()).unwrap();
        let mut stored: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        let mut listed: Vec<_> = PERMISSION_NAMES.iter().map(|n| n.to_string()).collect();
        stored.sort();
        listed.sort();
        assert_eq!(stored, listed);
        let all = serde_json::to_value(Permissions::all()).unwrap();
        assert!(
            all.as_object()
                .unwrap()
                .values()
                .all(|v| v == &serde_json::Value::Bool(true))
        );
    }
    #[test]
    fn admin_status_holds_every_permission_whatever_was_reported() {
        let mut variants = vec![Permissions::default(), Permissions::all()];
        for name in PERMISSION_NAMES {
            let mut only = serde_json::to_value(Permissions::default()).unwrap();
            only[*name] = true.into();
            variants.push(serde_json::from_value(only).unwrap());
        }
        for reported in variants {
            let status = admin(reported).with_role_authority();
            assert_eq!(status.permissions, Permissions::all());
            let value = serde_json::to_value(status.permissions).unwrap();
            for name in PERMISSION_NAMES {
                assert_eq!(value[*name], true, "{name}");
            }
            assert!(status.allowed_commands.is_empty());
            assert_eq!(status.can_edit_calibration, Some(true));
            assert!(camera_permission(&status) && voice_permission(&status));
            assert!(can_send_command_for_status(&status, "FirmwareUpdate"));
        }
    }
    #[test]
    fn non_admin_and_anonymous_status_is_unchanged() {
        let operator = Permissions {
            view_data: true,
            ..Default::default()
        };
        let mut status = admin(operator);
        status.roles = vec!["stream_admin".into()];
        assert_eq!(status.clone().with_role_authority().permissions, operator);
        let mut status = admin(operator);
        status.anonymous = true;
        assert_eq!(status.with_role_authority().permissions, operator);
        let mut status = admin(operator);
        status.authenticated = false;
        assert_eq!(status.with_role_authority().permissions, operator);
    }
}

#[cfg(test)]
mod backend_contract_tests {
    use super::*;
    use crate::backend_contract::{decode, fixture};
    #[test]
    fn session_status_decodes_signed_in_and_anonymous() {
        let operator: SessionStatus = decode("auth/session-operator");
        let operator = operator.with_role_authority();
        assert!(operator.authenticated && !operator.anonymous);
        assert_eq!(operator.username.as_deref(), Some("operator"));
        assert_eq!(operator.session_type.as_deref(), Some("session"));
        assert!(operator.permissions.view_data && operator.permissions.send_commands);
        assert_eq!(operator.allowed_commands, ["Abort", "StationMode"]);
        assert!(operator.expires_at_ms.is_some());
        assert_eq!(operator.station_role.as_deref(), Some("primary"));
        assert_eq!(
            operator.operating_mode.as_ref().unwrap()["effective_mode"],
            "normal"
        );
        let proxy = operator.command_proxy.as_ref().expect("command_proxy");
        assert!(proxy.supported && !proxy.reason.is_empty());
        // Every permission the UI knows is sent by the backend.
        let raw = fixture("auth/session-operator");
        for name in PERMISSION_NAMES {
            assert!(
                raw["permissions"].get(*name).is_some(),
                "backend permissions lack {name}"
            );
        }

        let anonymous: SessionStatus = decode("auth/session-anonymous");
        assert!(anonymous.anonymous && !anonymous.authenticated);
        assert!(anonymous.username.is_none() && anonymous.expires_at_ms.is_none());
        assert!(!anonymous.permissions.send_commands);
    }
    #[test]
    fn login_challenge_decodes() {
        let challenge: LoginChallengeResponse = decode("auth/challenge");
        assert_eq!(challenge.algorithm, "pbkdf2_sha256");
        assert!(challenge.iterations > 0);
        assert!(!challenge.challenge_id.is_empty());
        assert!(!challenge.salt_b64.is_empty() && !challenge.server_nonce_b64.is_empty());
    }
}

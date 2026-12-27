//! Setting, clearing and fetching sessions; login and logout.
use super::request_identity::{Purpose, SessionRequest};
use super::*;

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

const SESSION_CHANGED: &str = "The station or sign-in changed.";

fn capture_session_request(base: &str, purpose: Purpose) -> Result<SessionRequest, String> {
    let slot = CURRENT_SESSION.lock().map_err(|_| SESSION_CHANGED)?;
    let host = CURRENT_HOST_SCOPE.lock().map_err(|_| SESSION_CHANGED)?;
    if host.as_deref() != Some(host_scope_for_base(base).as_str()) {
        return Err(SESSION_CHANGED.into());
    }
    SessionRequest::capture(
        &REQUEST_REVISION,
        &SESSION_REFRESHES,
        &LOGIN_ATTEMPTS,
        slot.as_ref().map(|s| s.token.clone()),
        purpose,
    )
    .ok_or_else(|| SESSION_CHANGED.into())
}

/// All response effects, including persisted state, share the session mutation lock.
fn with_current<T>(
    owner: &SessionRequest,
    apply: impl FnOnce(&mut Option<StoredAuthSession>) -> T,
) -> Result<T, String> {
    let mut slot = CURRENT_SESSION.lock().map_err(|_| SESSION_CHANGED)?;
    if !owner.matches(
        &REQUEST_REVISION,
        &SESSION_REFRESHES,
        &LOGIN_ATTEMPTS,
        slot.as_ref().map(|s| s.token.as_str()),
    ) {
        return Err(SESSION_CHANGED.into());
    }
    Ok(apply(&mut slot))
}

fn signed_in(status: &SessionStatus) -> bool {
    status.authenticated && !status.anonymous
}

fn account_changed(before: &SessionStatus, after: &SessionStatus) -> bool {
    signed_in(before) != signed_in(after) || (signed_in(after) && before.username != after.username)
}

fn install_session(
    slot: &mut Option<StoredAuthSession>,
    mut session: StoredAuthSession,
    explicit_login: bool,
) {
    session.session = session.session.with_station_grants();
    let Ok(mut current) = CURRENT_STATUS.lock() else {
        return;
    };
    if account_changed(&current, &session.session) {
        account_left();
    }
    if explicit_login
        || slot
            .as_ref()
            .is_none_or(|previous| previous.token != session.token)
        || account_changed(&current, &session.session)
    {
        LOGIN_GENERATION.invalidate();
    }
    REQUEST_REVISION.invalidate();
    *current = session.session.clone();
    *slot = Some(session.clone());
    let host_scope = current_host_scope();
    if session.remember_me {
        write_storage_session(&host_scope, Some(&session));
    } else {
        clear_storage_session_for_host(&host_scope);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_current_session(session: StoredAuthSession) {
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        install_session(&mut slot, session, false);
    }
}

#[allow(dead_code)]
pub fn set_logged_out_status(status: SessionStatus) {
    if let Ok(mut slot) = CURRENT_SESSION.lock()
        && let Ok(mut current) = CURRENT_STATUS.lock()
    {
        if slot.is_some() || account_changed(&current, &status) {
            LOGIN_GENERATION.invalidate();
            account_left();
        }
        REQUEST_REVISION.invalidate();
        *slot = None;
        *current = status.with_station_grants();
        clear_storage_session_for_host(&current_host_scope());
    }
}

pub fn clear_current_session() {
    if let Ok(mut slot) = CURRENT_SESSION.lock() {
        clear_session(&mut slot);
    }
}

fn clear_session(slot: &mut Option<StoredAuthSession>) {
    let Ok(mut status) = CURRENT_STATUS.lock() else {
        return;
    };
    if slot.is_some() || signed_in(&status) {
        LOGIN_GENERATION.invalidate();
        account_left();
    }
    REQUEST_REVISION.invalidate();
    let old_token = slot.take().map(|s| s.token);
    *status = SessionStatus {
        station_name: status.station_name.clone(),
        station_role: status.station_role.clone(),
        station_pairing: status.station_pairing.clone(),
        ..SessionStatus::default()
    };
    clear_storage_session_for_host(&current_host_scope());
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
    let Ok(mut slot) = CURRENT_SESSION.lock() else {
        return;
    };
    let Ok(mut status) = CURRENT_STATUS.lock() else {
        return;
    };
    if slot.is_some() || signed_in(&status) {
        LOGIN_GENERATION.invalidate();
        account_left();
    }
    REQUEST_REVISION.invalidate();
    *slot = None;
    *status = SessionStatus::default();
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

fn install_status(
    owner: &SessionRequest,
    status: SessionStatus,
) -> Result<(SessionRequest, SessionStatus, bool), String> {
    with_current(owner, |slot| {
        // Some stations represent expiry as a successful guest response.
        let expired = slot.as_ref().is_some_and(|s| signed_in(&s.session)) && !signed_in(&status);
        if expired {
            clear_session(slot);
        }
        let mut current = CURRENT_STATUS.lock().map_err(|_| SESSION_CHANGED)?;
        if account_changed(&current, &status) {
            LOGIN_GENERATION.invalidate();
            account_left();
        }
        if authority_changed(&current, &status)
            || current.flightforge_grants != status.flightforge_grants
        {
            REQUEST_REVISION.invalidate();
        }
        *current = status.clone();
        if let Some(session) = slot.as_mut() {
            session.session = status.clone();
            if session.remember_me {
                write_storage_session(&current_host_scope(), Some(session));
            }
        }
        #[cfg(target_arch = "wasm32")]
        configure_browser_discovery(status.station_pairing.as_ref());
        owner
            .after_change(&REQUEST_REVISION, slot.as_ref().map(|s| s.token.clone()))
            .map(|next| (next, status, expired))
            .ok_or_else(|| SESSION_CHANGED.to_string())
    })?
}

fn expire_for_anonymous_retry(owner: &SessionRequest) -> Result<SessionRequest, String> {
    with_current(owner, |slot| {
        clear_session(slot);
        owner.after_change(&REQUEST_REVISION, None)
    })?
    .ok_or_else(|| SESSION_CHANGED.into())
}

pub async fn fetch_session_status(
    base: &str,
    skip_tls_verify: bool,
) -> Result<SessionStatus, String> {
    SessionCheck::start(base)?.read(skip_tls_verify).await
}

/// One dashboard read owns its reply and any paired-station discovery.
/// Keep this owner across awaits, including the optional anonymous retry.
pub(crate) struct SessionCheck {
    owner: SessionRequest,
    url: String,
    lost_login: bool,
}

impl SessionCheck {
    pub(crate) fn start(base: &str) -> Result<Self, String> {
        use crate::telemetry_dashboard::station_link;
        if base == station_link::LOCAL_BASE && station_link::is_local() {
            init_from_storage(base);
        }
        Ok(Self {
            url: build_url(base, "/api/auth/session")?,
            owner: capture_session_request(base, Purpose::Refresh)?,
            lost_login: false,
        })
    }

    pub(crate) fn is_current(&self) -> bool {
        with_current(&self.owner, |_| ()).is_ok()
    }

    pub(crate) fn lost_login(&self) -> bool {
        self.lost_login
    }

    pub(crate) async fn read(&mut self, skip_tls_verify: bool) -> Result<SessionStatus, String> {
        let had_credential = self.owner.token().is_some();
        let url = &self.url;
        read_owned_status(
            &mut self.owner,
            &mut self.lost_login,
            async |token: Option<&str>| {
                if had_credential && token.is_none() {
                    debug_log::append("[auth] saved session rejected; checking again without it");
                }
                auth_request("GET", url, None, token, skip_tls_verify).await
            },
        )
        .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn paired_session(&self) -> Option<StoredAuthSession> {
        with_current(&self.owner, |slot| slot.clone())
            .ok()
            .flatten()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn accept_paired_address(
        &mut self,
        base: &str,
        status: SessionStatus,
    ) -> Option<SessionStatus> {
        // Match the ordinary session reader. Capture the station's actual
        // grants before applying compatibility defaults for older stations.
        let status = status.with_station_grants().with_role_authority();
        let updated = with_current(&self.owner, |slot| {
            let mut session = slot.clone()?;
            let changed = {
                let mut host = CURRENT_HOST_SCOPE.lock().ok()?;
                let next = host_scope_for_base(base);
                let changed = host.as_ref() != Some(&next);
                *host = Some(next);
                changed
            };
            session.session = status.clone();
            install_session(slot, session, changed);
            self.owner
                .after_change(&REQUEST_REVISION, slot.as_ref().map(|s| s.token.clone()))
        });
        self.owner = updated.ok()??;
        Some(status)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
async fn read_session_status(
    mut owner: SessionRequest,
    read: impl AsyncFnMut(Option<&str>) -> Result<String, RequestError>,
) -> Result<SessionStatus, String> {
    read_owned_status(&mut owner, &mut false, read).await
}

async fn read_owned_status(
    owner: &mut SessionRequest,
    lost_login: &mut bool,
    mut read: impl AsyncFnMut(Option<&str>) -> Result<String, RequestError>,
) -> Result<SessionStatus, String> {
    with_current(owner, |_| ())?;
    let mut reply = read(owner.token()).await;
    if reply.as_ref().is_err_and(|error| error.unauthorized) && owner.token().is_some() {
        let was_signed_in = with_current(owner, |slot| {
            slot.as_ref().is_some_and(|s| signed_in(&s.session))
        })?;
        *owner = expire_for_anonymous_retry(owner)?;
        *lost_login = was_signed_in;
        with_current(owner, |_| ())?;
        reply = read(None).await;
    }
    with_current(owner, |_| ())?;
    let text = reply.map_err(|error| error.message)?;
    let status = serde_json::from_str::<SessionStatus>(&text)
        .map_err(|e| format!("invalid auth JSON: {e}"))?
        .with_station_grants()
        .with_role_authority();
    let (next, status, expired) = install_status(owner, status)?;
    *lost_login |= expired;
    *owner = next;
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
pub(super) fn build_native_auth_client(skip_tls_verify: bool) -> Result<reqwest::Client, String> {
    build_native_http_client(skip_tls_verify, AUTH_HTTP_TIMEOUT, AUTH_HTTP_TIMEOUT)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn format_native_auth_error(raw: &str, skip_tls_verify: bool) -> String {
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

pub(super) fn body_looks_like_html(body: &str) -> bool {
    let trimmed = body.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.contains("<body")
        || lower.contains("<script")
}

pub(super) fn compact_error_body(body: &str) -> Option<String> {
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
pub(super) fn format_http_error(status: u16, body: &str) -> String {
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
pub(super) fn format_http_error(status: reqwest::StatusCode, body: &str) -> String {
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
    let owner = capture_session_request(base, Purpose::Read)?;
    let reply = auth_request("GET", &url, None, None, skip_tls_verify).await;
    with_current(&owner, |_| ())?;
    let text = reply.map_err(|error| error.message)?;
    serde_json::from_str::<SessionStatus>(&text).map_err(|e| format!("invalid auth JSON: {e}"))
}

async fn post_login(
    owner: &SessionRequest,
    url: &str,
    body: &str,
    skip_tls_verify: bool,
) -> Result<String, String> {
    with_current(owner, |_| ())?;
    let reply = auth_request("POST", url, Some(body), owner.token(), skip_tls_verify).await;
    finish_login_reply(owner, reply)
}

fn finish_login_reply(
    owner: &SessionRequest,
    reply: Result<String, RequestError>,
) -> Result<String, String> {
    // A challenge or proof denial rejects the proposed login. The status
    // endpoint remains authoritative about the established credential.
    with_current(owner, |_| ())?;
    reply.map_err(|error| error.message)
}

pub async fn login(
    base: &str,
    skip_tls_verify: bool,
    username: &str,
    password: &str,
    remember_me: bool,
) -> Result<StoredAuthSession, String> {
    let owner = capture_session_request(base, Purpose::ChangeLogin)?;
    let challenge_url = build_url(base, "/api/auth/challenge")?;
    let challenge_body =
        serde_json::to_string(&LoginChallengeRequest { username }).map_err(|e| e.to_string())?;
    let challenge_text =
        post_login(&owner, &challenge_url, &challenge_body, skip_tls_verify).await?;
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
    let text = post_login(&owner, &url, &body, skip_tls_verify).await?;
    let response = serde_json::from_str::<LoginResponse>(&text)
        .map_err(|e| format!("invalid auth JSON: {e}"))?;
    let stored = StoredAuthSession {
        token: response.token,
        session: response.session,
        remember_me,
    };
    with_current(&owner, |slot| install_session(slot, stored.clone(), true))?;
    debug_log::append("[auth] login succeeded");
    Ok(stored)
}

pub(super) fn normalize_username(username: &str) -> String {
    username.trim().to_ascii_lowercase()
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn auth_proof_message(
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

pub(super) async fn build_login_request(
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
    let owner = capture_session_request(base, Purpose::ChangeLogin)?;
    let _ = auth_request("POST", &url, None, owner.token(), skip_tls_verify).await;
    with_current(&owner, clear_session)?;
    debug_log::append("[auth] logout completed");
    Ok(())
}

/// A local station (demo, replay file) answers its own session routes.
pub(super) fn local_auth(
    method: &str,
    url: &str,
    body: Option<&str>,
) -> Option<Result<String, RequestError>> {
    let reply = crate::telemetry_dashboard::station_link::request_url(
        method,
        url,
        body.map(str::as_bytes),
    )?;
    Some(if reply.ok() {
        Ok(reply.text())
    } else {
        Err(RequestError::http(
            reply.status,
            format!("HTTP {}: {}", reply.status, reply.text()),
        ))
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "session_change_tests.rs"]
mod session_change_tests;

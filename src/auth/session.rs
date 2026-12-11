//! Setting, clearing and fetching sessions; login and logout.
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

pub fn set_current_session(mut session: StoredAuthSession) {
    session.session = session.session.with_station_grants();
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
    let status = status.with_station_grants();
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
        .with_station_grants()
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
    let _ = auth_request_post_empty(&url, skip_tls_verify).await;
    clear_current_session();
    debug_log::append("[auth] logout completed");
    Ok(())
}

/// A local station (demo, replay file) answers its own session routes.
pub(super) fn local_auth(
    method: &str,
    url: &str,
    body: Option<&str>,
) -> Option<Result<String, String>> {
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

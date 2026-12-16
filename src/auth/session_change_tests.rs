use super::*;

// Serialized synthetic state with an empty host. The storage helpers return
// immediately for this scope; no real preferences or credentials are read.
struct Fixture {
    session: Option<StoredAuthSession>,
    status: SessionStatus,
    host: Option<String>,
}

impl Fixture {
    fn enter() -> Self {
        hold_station_identity_for_test();
        let mut slot = CURRENT_SESSION.lock().unwrap();
        let mut host = CURRENT_HOST_SCOPE.lock().unwrap();
        let mut status = CURRENT_STATUS.lock().unwrap();
        REQUEST_REVISION.invalidate();
        LOGIN_GENERATION.invalidate();
        Self {
            session: slot.take(),
            host: host.replace(String::new()),
            status: std::mem::take(&mut *status),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let mut slot = CURRENT_SESSION.lock().unwrap();
        REQUEST_REVISION.invalidate();
        LOGIN_GENERATION.invalidate();
        *slot = self.session.take();
        *CURRENT_STATUS.lock().unwrap() = std::mem::take(&mut self.status);
        *CURRENT_HOST_SCOPE.lock().unwrap() = self.host.take();
    }
}

fn synthetic_session(label: &str) -> StoredAuthSession {
    StoredAuthSession {
        token: format!("fixture-{label}"),
        remember_me: false,
        session: SessionStatus {
            username: Some(label.into()),
            authenticated: true,
            ..Default::default()
        },
    }
}

#[test]
fn superseded_session_reply_and_unauthorized_cannot_replace_current_login() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let delayed = capture_session_request("", Purpose::Refresh).unwrap();
    set_current_session(synthetic_session("second"));
    let generation = login_generation();
    assert!(install_status(&delayed, SessionStatus::default()).is_err());
    assert!(expire_for_anonymous_retry(&delayed).is_err());
    assert_eq!(login_generation(), generation);
    assert_eq!(current_status().username.as_deref(), Some("second"));
}

#[test]
fn expiry_can_retry_only_under_the_anonymous_identity_it_created() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let signed_in = login_generation();
    let fetch = capture_session_request("", Purpose::Refresh).unwrap();
    let retry = expire_for_anonymous_retry(&fetch).unwrap();
    assert!(retry.token().is_none());
    assert_ne!(login_generation(), signed_in);
    assert!(expire_for_anonymous_retry(&fetch).is_err());
    assert!(with_current(&retry, |_| ()).is_ok());

    set_current_session(synthetic_session("first"));
    assert!(install_status(&retry, SessionStatus::default()).is_err());
    assert_eq!(current_status().username.as_deref(), Some("first"));
}

#[test]
fn same_account_grant_changes_retire_requests_but_keep_the_login_generation() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let generation = login_generation();
    let pending = capture_session_request("", Purpose::Read).unwrap();
    let refresh = capture_session_request("", Purpose::Refresh).unwrap();
    let mut status = current_status();
    status.permissions.view_data = true;
    install_status(&refresh, status).unwrap();
    assert_eq!(login_generation(), generation);
    assert!(with_current(&pending, |_| ()).is_err());

    let older = capture_session_request("", Purpose::Refresh).unwrap();
    let newer = capture_session_request("", Purpose::Refresh).unwrap();
    install_status(&newer, current_status()).unwrap();
    assert!(expire_for_anonymous_retry(&older).is_err());
    assert!(current_status().permissions.view_data);
    let first_logout = capture_session_request("", Purpose::ChangeLogin).unwrap();
    let newer_login = capture_session_request("", Purpose::ChangeLogin).unwrap();
    with_current(&newer_login, |slot| {
        install_session(slot, synthetic_session("first"), true)
    })
    .unwrap();
    assert!(with_current(&first_logout, clear_session).is_err());
    assert_ne!(login_generation(), generation);
}

#[test]
fn an_unsuccessful_login_does_not_retire_ongoing_page_reads() {
    let _fixture = Fixture::enter();
    let page = request_identity().unwrap();
    let check = capture_session_request("", Purpose::Refresh).unwrap();
    let first = capture_session_request("", Purpose::ChangeLogin).unwrap();
    let next = capture_session_request("", Purpose::ChangeLogin).unwrap();
    assert!(with_current(&check, |_| ()).is_err());
    assert!(with_current(&first, |_| ()).is_err());
    assert!(with_current(&next, |_| ()).is_ok());
    assert!(request_identity_is_current(&page));
}

#[test]
fn a_return_to_the_original_station_does_not_revive_an_old_request() {
    let _fixture = Fixture::enter();
    let delayed = capture_session_request("", Purpose::Refresh).unwrap();
    let generation = login_generation();
    // Both these scope restorations are memory-only under native host tests.
    init_from_storage(crate::telemetry_dashboard::station_link::LOCAL_BASE);
    assert!(capture_session_request("", Purpose::Read).is_err());
    assert_ne!(login_generation(), generation);
    let next = login_generation();
    init_from_storage("");
    assert_ne!(login_generation(), next);
    assert!(install_status(&delayed, SessionStatus::default()).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn current_unauthorized_retries_once_and_only_without_the_rejected_credential() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let mut sent = Vec::new();
    let owner = capture_session_request("", Purpose::Refresh).unwrap();
    let status = read_session_status(owner, async |token| {
        sent.push(token.is_some());
        if token.is_some() {
            Err(RequestError::http(401, "expired".into()))
        } else {
            Ok(r#"{"anonymous":true}"#.into())
        }
    })
    .await
    .unwrap();
    assert_eq!(sent, [true, false]);
    assert!(status.anonymous);
    assert!(current_session().is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn a_truncated_rejection_still_retires_the_previous_login() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    assert!(!RequestError::unreadable(502).unauthorized);
    let owner = capture_session_request("", Purpose::Refresh).unwrap();
    let mut sent = Vec::new();
    let result = read_session_status(owner, async |token| {
        sent.push(token.is_some());
        Err(RequestError::unreadable(if token.is_some() {
            401
        } else {
            502
        }))
    })
    .await;
    assert!(result.is_err());
    assert_eq!(sent, [true, false]);
    assert!(current_session().is_none());
    assert!(!current_status().authenticated);
}

#[tokio::test(flavor = "current_thread")]
async fn delayed_unauthorized_does_not_retry_after_a_new_login() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let owner = capture_session_request("", Purpose::Refresh).unwrap();
    let mut reads = 0;
    let result = read_session_status(owner, async |_| {
        reads += 1;
        set_current_session(synthetic_session("second"));
        Err(RequestError::http(401, "expired".into()))
    })
    .await;
    assert_eq!(reads, 1);
    assert!(result.is_err());
    assert_eq!(current_status().username.as_deref(), Some("second"));
}

#[tokio::test(flavor = "current_thread")]
async fn login_during_anonymous_retry_discards_the_guest_reply() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let owner = capture_session_request("", Purpose::Refresh).unwrap();
    let result = read_session_status(owner, async |token| {
        if token.is_some() {
            Err(RequestError::http(401, "expired".into()))
        } else {
            set_current_session(synthetic_session("second"));
            Ok(r#"{"anonymous":true}"#.into())
        }
    })
    .await;
    assert!(result.is_err());
    assert_eq!(current_status().username.as_deref(), Some("second"));
}

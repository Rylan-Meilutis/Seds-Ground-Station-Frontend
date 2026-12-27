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

#[test]
fn rejected_sign_in_preserves_the_established_login_and_pending_page_read() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let login = login_generation();
    let page = request_identity().unwrap();
    let pending = capture_session_request("", Purpose::Read).unwrap();
    let attempt = capture_session_request("", Purpose::ChangeLogin).unwrap();
    let denied = finish_login_reply(&attempt, Err(RequestError::http(401, "denied".into())));
    assert_eq!(denied.unwrap_err(), "denied");
    assert_eq!(current_status().username.as_deref(), Some("first"));
    assert_eq!(login_generation(), login);
    assert!(request_identity_is_current(&page));
    assert!(with_current(&pending, |_| ()).is_ok());
}

#[test]
fn delayed_remembered_session_cannot_undo_a_return_to_the_previous_station() {
    let _fixture = Fixture::enter();
    restore_for_host("fixture-a".into(), |_| {
        assert!(CURRENT_SESSION.try_lock().is_ok());
        assert!(CURRENT_STATUS.try_lock().is_ok());
        assert!(CURRENT_HOST_SCOPE.try_lock().is_ok());
        restore_for_host(String::new(), |_| None);
        Some(synthetic_session("obsolete"))
    });
    assert_eq!(current_host_scope(), "");
    assert!(current_session().is_none());
    assert!(!current_status().authenticated);
}

#[test]
fn late_restore_cannot_replace_a_new_login_at_the_same_address() {
    let _fixture = Fixture::enter();
    // Only an empty host is used for session installation. Restore is injected.
    restore_for_host("fixture-a".into(), |_| None);
    restore_for_host(String::new(), |_| {
        let mut slot = CURRENT_SESSION.lock().unwrap();
        let replacement = synthetic_session("new");
        REQUEST_REVISION.invalidate();
        LOGIN_GENERATION.invalidate();
        *CURRENT_STATUS.lock().unwrap() = replacement.session.clone();
        *slot = Some(replacement);
        Some(synthetic_session("obsolete"))
    });
    assert_eq!(current_status().username.as_deref(), Some("new"));
}

#[tokio::test(flavor = "current_thread")]
async fn old_failure_cannot_publish_or_discover_with_a_newer_refresh_at_the_same_address() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let mut initial = SessionCheck::start("").unwrap();
    let mut newer = None;
    let result = read_owned_status(&mut initial.owner, &mut initial.lost_login, async |_| {
        newer = Some(SessionCheck::start("").unwrap());
        Err(RequestError::unreadable(502))
    })
    .await;
    assert!(result.is_err());
    assert!(newer.unwrap().is_current());
    assert!(!initial.is_current());
    assert!(initial.paired_session().is_none());
    assert!(
        initial
            .accept_paired_address("", SessionStatus::default())
            .is_none()
    );
    assert_eq!(current_host_scope(), "");
    assert_eq!(current_status().username.as_deref(), Some("first"));
}

#[tokio::test(flavor = "current_thread")]
async fn guest_failure_after_a_truncated_rejection_belongs_to_the_expired_login() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let mut initial = SessionCheck::start("").unwrap();
    let mut sent = Vec::new();
    let result = read_owned_status(&mut initial.owner, &mut initial.lost_login, async |token| {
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
    assert!(initial.is_current());
    assert!(initial.lost_login());
    assert!(initial.paired_session().is_none());
    let mut retry = SessionCheck::start("").unwrap();
    let next = read_owned_status(&mut retry.owner, &mut retry.lost_login, async |_| {
        Ok(r#"{"anonymous":true}"#.into())
    })
    .await
    .unwrap();
    assert!(next.anonymous && retry.is_current());
    assert!(!initial.is_current());
}

#[test]
fn recovery_exposes_the_same_normalized_grants_as_the_next_session_read() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let mut check = SessionCheck::start("").unwrap();
    let mut received = current_status();
    received.roles = vec!["admin".into()];
    received.permissions = Default::default();
    received.flightforge_grants = None;
    let expected = received.clone().with_station_grants().with_role_authority();
    let installed = check.accept_paired_address("", received).unwrap();
    assert_eq!(installed, expected);
    assert_eq!(installed, current_status());
    assert_eq!(installed, current_session().unwrap().session);
    assert!(installed.permissions.view_data);
    assert!(check.is_current());
}

#[tokio::test(flavor = "current_thread")]
async fn initial_check_keeps_ownership_of_its_own_grant_update() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("first"));
    let mut check = SessionCheck::start("").unwrap();
    let before = request_identity().unwrap();
    let mut next = current_status();
    next.permissions.view_data = true;
    let json = serde_json::to_string(&next).unwrap();
    read_owned_status(&mut check.owner, &mut check.lost_login, async |_| {
        Ok(json.clone())
    })
    .await
    .unwrap();
    assert!(!request_identity_is_current(&before));
    assert!(check.is_current());
    assert!(!check.lost_login());
}

/// Remembered voice intent is keyed by `account_epoch`: a renewed session of
/// the same account keeps the epoch; another account or a sign-out moves it.
#[test]
fn account_epoch_moves_only_when_the_account_does() {
    let _fixture = Fixture::enter();
    set_current_session(synthetic_session("ada"));
    let ada = account_epoch();
    let mut renewed = synthetic_session("ada");
    renewed.token = "fixture-ada-renewed".into();
    set_current_session(renewed);
    assert_eq!(account_epoch(), ada);
    set_current_session(synthetic_session("bob"));
    let bob = account_epoch();
    assert_ne!(bob, ada);
    clear_current_session();
    assert_ne!(account_epoch(), bob);
    let signed_out = account_epoch();
    set_current_session(synthetic_session("ada"));
    assert_ne!(account_epoch(), signed_out);
    assert_ne!(account_epoch(), ada);
}

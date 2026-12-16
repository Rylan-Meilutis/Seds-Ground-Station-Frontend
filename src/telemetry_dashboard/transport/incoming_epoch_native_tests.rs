//! Real owned loopback GET -> production observer admission -> queue/reducer tests.
use super::*;
use std::{
    future::Future,
    io::{Read, Write},
    net::TcpListener,
    pin::Pin,
    time::Duration,
};

mod harness;
mod reseed_rotation;
pub(in crate::telemetry_dashboard) use harness::*;

fn child(name: &str) -> bool {
    let exact = format!("telemetry_dashboard::transport::incoming_epoch_native_tests::{name}");
    if std::env::var("GS_INCOMING_EPOCH_CHILD").as_deref() == Ok(&exact) {
        return true;
    }
    let root = std::env::temp_dir().join(format!(
        "gs-incoming-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &exact, "--nocapture"])
        .env("GS_INCOMING_EPOCH_CHILD", &exact)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .current_dir(&root)
        .output()
        .unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    false
}

#[tokio::test(flavor = "current_thread")]
async fn actual_mode_readback_retires_queued_rows_but_closing_allows_matching_readonly_data() {
    if !child("actual_mode_readback_retires_queued_rows_but_closing_allows_matching_readonly_data")
    {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    mode_get(&dom).await;
    let (notifications, history, unread) = dom.in_scope(ScopeId::ROOT, || {
        (
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<u64>::new()),
        )
    });
    let flight = dom.in_scope(ScopeId::ROOT, || {
        let flight = Signal::new("Armed".to_string());
        mode_live_view::register(mode_live_view::Mounted {
            alive: dashboard_alive(),
            mount: dashboard_gen(),
            flight_state: flight,
            launch_clock: Signal::new(None),
            board_status: Signal::new(Vec::new()),
            network_topology: Signal::new(NetworkTopologyMsg::default()),
            action_policy: Signal::new(ActionPolicyMsg::default_locked()),
            notifications,
            sequence_status: Signal::new(sequence_progress_host::StatusObservation::default()),
            sequence_progress: Signal::new(sequence_progress_model::Model::default()),
            fill_targets: Signal::new(None),
            network_time: Signal::new(None),
            rocket_gps: Signal::new(Some((42., -78.))),
            rocket_gps_altitude: Signal::new(Some(99.)),
        });
        flight
    });
    let condition_connection = dom.in_scope(ScopeId::ROOT, || {
        let old = PersistentNotification {
            id: 41,
            timestamp_ms: 1,
            message: "Original domain history".into(),
            persistent: true,
            action_label: Some("Old action".into()),
            action_cmd: Some("StartFill".into()),
        };
        let mut popup = notifications;
        popup.set(vec![old.clone()]);
        let mut archive = history;
        archive.set(vec![old]);
        ALERT_CONDITION_VIEW.write().begin_connection()
    });
    let first = telemetry("owner-A:epoch-1", 7.);
    let original = dom.in_scope(ScopeId::ROOT, || {
        let permit = incoming_epoch::PacketPermit::capture(&first).unwrap();
        assert!(try_handle_ws_telemetry_message_fast(
            &first,
            notifications,
            history,
            unread
        ));
        assert_eq!(TELEMETRY_QUEUE.lock().unwrap().len(), 1);
        permit
    });
    let mut closed = station_mode_contract::tests::example_snapshot();
    closed.admissions_open = false;
    server.set(&closed);
    mode_get(&dom).await;
    dom.in_scope(ScopeId::ROOT, || {
        assert!(station_policy_context::capture_current().is_err());
        original.check_current().unwrap();
        assert_eq!(
            &*flight.read(),
            "Armed",
            "ordinary closure must not clear matching applied read-only facts"
        );
        let rows = drain_telemetry_queue_for_frame();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].values[0], Some(7.));
        assert!(try_handle_ws_telemetry_message_fast(
            &first,
            notifications,
            history,
            unread
        ));
        assert_eq!(TELEMETRY_QUEUE.lock().unwrap().len(), 1);
    });
    server.status.store(503, Ordering::Release);
    assert!(mode_get_completion(&dom).await.is_err());
    dom.in_scope(ScopeId::ROOT, || {
        original.check_current().unwrap();
        station_policy_context::capture_emergency_current()
            .unwrap()
            .check_current()
            .unwrap();
        assert_eq!(
            &*flight.read(),
            "Armed",
            "ModeGET outage must not erase the retained applied read-only context"
        );
    });
    closed.admissions_open = true;
    closed.policy_epoch = Some("owner-A:epoch-2".into());
    let pair = closed.current.as_mut().unwrap();
    pair.id = "third-sim".into();
    pair.mode_id = "custom α".into();
    pair.simulation = true;
    server.set(&closed);
    mode_get(&dom).await;
    dom.in_scope(ScopeId::ROOT, || {
        assert!(original.check_current().is_err());
        assert_eq!(&*flight.read(), "Unknown", "actual owned admission cleared mounted current facts");
        assert!(notifications.read().is_empty(), "old live popup cannot supply a fresh new-domain action");
        assert_eq!(history.read()[0].id, 41, "immutable history cache survives current-domain clearing");
        let conditions = alert_conditions::Snapshot { active_display_occurrence_ids: None, outage_ack_targets: None, version: 1, authority: "new-domain-condition-authority".into(), revision: 1,
            complete: true, evaluated: Vec::new(), awaiting_evidence: Vec::new(), persistence_error: None, records: Vec::new() };
        assert_eq!(ALERT_CONDITION_VIEW.write().ingest(condition_connection, conditions), alert_conditions::Ingest::Accepted,
            "matching new-domain conditions use the SAME live socket token, without reconnect");
        assert!(station_mode_observer::OBSERVED.read().as_ref().unwrap().value.current.as_ref().unwrap().simulation);
        assert!(TELEMETRY_QUEUE.lock().unwrap().is_empty(), "actual admission hook clears old rows BEFORE new mode publication");
        assert!(try_handle_ws_telemetry_message_fast(&first, notifications, history, unread));
        assert!(drain_telemetry_queue_for_frame().is_empty(), "late original producer epoch never becomes current");
        let fresh = telemetry("owner-A:epoch-2", 9.);
        assert!(try_handle_ws_telemetry_message_fast(&fresh, notifications, history, unread));
        let rows = drain_telemetry_queue_for_frame(); assert_eq!(rows.len(), 1); assert_eq!(rows[0].values[0], Some(9.));
        // Session invalidations do not carry grants and still belong to this connection.
        assert!(incoming_epoch::PacketPermit::capture(r#"{"ty":"SessionChanged","epoch_scope":"mode","policy_epoch":"owner-A:epoch-2"}"#).is_ok());
        assert!(incoming_epoch::PacketPermit::capture(r#"{"ty":"SessionChanged","epoch_scope":"mode","policy_epoch":"owner-A:epoch-1"}"#).is_err());
        assert!(incoming_epoch::PacketPermit::capture(r#"{"ty":"SessionChanged"}"#).is_err());
        assert!(incoming_epoch::PacketPermit::capture(r#"{"ty":"ActionPolicy","epoch_scope":"independent","data":{}}"#).is_err());
        assert!(incoming_epoch::PacketPermit::capture(r#"{"ty":"Telemetry","epoch_scope":"mode","policy_epoch":"owner-A:epoch-2","policy_epoch":"owner-A:epoch-2","data":{}}"#).is_err());
    });
}

#[tokio::test(flavor = "current_thread")]
async fn actual_new_vdom_cannot_revive_old_seal_from_same_epoch_mode_get() {
    if !child("actual_new_vdom_cannot_revive_old_seal_from_same_epoch_mode_get") {
        return;
    }
    let server = Server::new();
    let first = dom(&server.base);
    mode_get(&first).await;
    let seal = first.in_scope(ScopeId::ROOT, || {
        station_policy_context::capture_emergency_current().unwrap()
    });
    first.in_scope(ScopeId::ROOT, || {
        seal.check_current().unwrap();
        bump_frontend_data_clear_epoch();
        seal.check_current().unwrap();
    });
    drop(first);
    let second = dom(&server.base);
    second.in_scope(ScopeId::ROOT, || assert!(seal.check_current().is_err()));
    mode_get(&second).await;
    second.in_scope(ScopeId::ROOT, || {
        assert!(
            seal.check_current().is_err(),
            "new authenticated observer proof must not rehabilitate old seal"
        );
        station_policy_context::capture_emergency_current()
            .unwrap()
            .check_current()
            .unwrap();
    });
}

#[tokio::test(flavor = "current_thread")]
async fn live_http_captures_before_first_poll_checks_original_echo_and_retires_held_replies() {
    if !child("live_http_captures_before_first_poll_checks_original_echo_and_retires_held_replies")
    {
        return;
    }
    let server = LiveServer::new();
    let dom = dom(&server.base);
    mode_get(&dom).await;
    let mut old = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    server.state.lock().unwrap().mode.policy_epoch = Some("owner-A:epoch-2".into());
    mode_get(&dom).await;
    assert!(in_dom(&dom, old.as_mut()).await.is_err());
    assert!(
        server.state.lock().unwrap().live_requests.is_empty(),
        "retired before first poll sends ZERO HTTP requests"
    );
    let mut fresh = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    assert_eq!(in_dom(&dom, fresh.as_mut()).await.unwrap(), "Idle");
    assert!(
        server.state.lock().unwrap().live_requests[0]
            .to_ascii_lowercase()
            .contains("x-station-policy-epoch: owner-a:epoch-2")
    );
    for bad in [Headers::Missing, Headers::Wrong, Headers::Duplicate] {
        server.state.lock().unwrap().headers = bad;
        let mut request = dom.in_scope(ScopeId::ROOT, || {
            Box::pin(http_get_json::<FlightState>("/flightstate"))
        });
        assert!(
            in_dom(&dom, request.as_mut()).await.is_err(),
            "unproven/mismatched/duplicate original response metadata must fail"
        );
    }
    let held = Gate::default();
    {
        let mut state = server.state.lock().unwrap();
        state.headers = Headers::Correct;
        state.gate = Some(held.clone());
    }
    let mut request = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    wait_held(&dom, request.as_mut(), &held).await;
    {
        let mut state = server.state.lock().unwrap();
        state.mode.policy_epoch = Some("owner-A:epoch-3".into());
        state.value = "Launch".into();
    }
    mode_get(&dom).await;
    held.release();
    assert!(
        in_dom(&dom, request.as_mut()).await.is_err(),
        "unchanged held old200 cannot apply to new epoch"
    );
    let mut fresh = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    assert_eq!(in_dom(&dom, fresh.as_mut()).await.unwrap(), "Launch");
    let held = Gate::default();
    {
        let mut state = server.state.lock().unwrap();
        state.status = 401;
        state.gate = Some(held.clone());
    }
    let mut request = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    wait_held(&dom, request.as_mut(), &held).await;
    dom.in_scope(ScopeId::ROOT, || {
        auth::set_current_session(auth::StoredAuthSession {
            token: "replacement-token".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                permissions: auth::Permissions {
                    view_data: true,
                    send_commands: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        })
    });
    {
        let mut state = server.state.lock().unwrap();
        state.status = 200;
        state.mode.principal_context = "replacement-session".into();
    }
    mode_get(&dom).await;
    held.release();
    assert!(in_dom(&dom, request.as_mut()).await.is_err());
    dom.in_scope(ScopeId::ROOT, || {
        assert_eq!(auth::current_token().as_deref(), Some("replacement-token"))
    });
    let mut fresh = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(http_get_json::<FlightState>("/flightstate"))
    });
    assert_eq!(
        in_dom(&dom, fresh.as_mut()).await.unwrap(),
        "Launch",
        "late401 does not disable renewed session's fresh owned read"
    );
    let state = server.state.lock().unwrap();
    assert_eq!(
        state.live_requests.len(),
        8,
        "no automatic retry or response-driven replay"
    );
    assert!(
        state.live_requests[6]
            .to_ascii_lowercase()
            .contains("authorization: bearer incoming-token")
    );
    assert!(
        state.live_requests[7]
            .to_ascii_lowercase()
            .contains("authorization: bearer replacement-token")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn actual_sequence_poller_remains_bounded_when_closing_503_unknown_and_auth_retires() {
    if !child("actual_sequence_poller_remains_bounded_when_closing_503_unknown_and_auth_retires") {
        return;
    }
    let server = LiveServer::new();
    server.state.lock().unwrap().mode.admissions_open = false;
    let mut dom = dom_with(progress_poll_component, &server.base);
    mode_get(&dom).await;
    assert!(
        dom.in_scope(ScopeId::ROOT, station_policy_context::capture_current)
            .is_err()
    );
    drive_poll_window(&mut dom, &server).await;
    assert!(
        server.state.lock().unwrap().gse_requests.len() >= 2,
        "readonly matching-epoch Closing GETs actually occur"
    );
    let before = server.state.lock().unwrap().gse_requests.len();
    server.state.lock().unwrap().status = 503;
    drive_poll_window(&mut dom, &server).await;
    assert!(
        server.state.lock().unwrap().gse_requests.len() > before,
        "503 retries remain scheduled"
    );
    {
        let mut state = server.state.lock().unwrap();
        state.mode.backend_instance = "replacement-unknown-process".into();
        state.mode.current = None;
        state.mode.policy_epoch = None;
        state.status = 200;
    }
    mode_get_completion(&dom).await.unwrap();
    let before = server.state.lock().unwrap().gse_requests.len();
    drive_poll_window(&mut dom, &server).await;
    assert!(
        server.state.lock().unwrap().gse_requests.len() <= before + 1,
        "unknown context cannot start repeated reads; at most one previously issued original-epoch request may still arrive"
    );
    dom.in_scope(ScopeId::APP, || {
        let status = consume_context::<Signal<sequence_progress_host::StatusObservation>>();
        assert!(
            !status.read().current_binding(),
            "old response cannot become current while applied context is unknown"
        );
    });
    let before_renewal = server.state.lock().unwrap().gse_requests.len();
    dom.in_scope(ScopeId::ROOT, || {
        auth::set_current_session(auth::StoredAuthSession {
            token: "renewed-poll-token".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                permissions: auth::Permissions {
                    view_data: true,
                    send_commands: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        })
    });
    {
        let mut state = server.state.lock().unwrap();
        state.mode = station_mode_contract::tests::example_snapshot();
        state.mode.policy_epoch = Some("owner-A:epoch-2".into());
        state.mode.principal_context = "renewed-poll-session".into();
        state.mode.admissions_open = false;
    }
    mode_get(&dom).await;
    drive_poll_window(&mut dom, &server).await;
    assert!(
        server.state.lock().unwrap().gse_requests.len() > before_renewal,
        "new session obtains fresh owned readonly status without reviving old mutators"
    );
    dom.in_scope(ScopeId::APP, || {
        let status = consume_context::<Signal<sequence_progress_host::StatusObservation>>();
        assert!(
            status.read().current_binding(),
            "fresh renewed-session readonly status genuinely publishes"
        );
    });
    assert!(
        dom.in_scope(ScopeId::ROOT, station_policy_context::capture_current)
            .is_err()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn actual_dashboard_reset_uses_original_mode_permit_and_preserves_archives() {
    if !child("actual_dashboard_reset_uses_original_mode_permit_and_preserves_archives") {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    mode_get(&dom).await;
    let (archive, notifications, unread) = dom.in_scope(ScopeId::ROOT, || {
        (
            Signal::new(vec![PersistentNotification {
                id: 77,
                timestamp_ms: 1,
                message: "Immutable archived event".into(),
                persistent: true,
                action_label: None,
                action_cmd: None,
            }]),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<u64>::new()),
        )
    });
    let mut current = station_mode_contract::tests::example_snapshot();
    current.admissions_open = false;
    server.set(&current);
    mode_get(&dom).await;
    let before = dom.in_scope(ScopeId::ROOT, || {
        assert!(station_policy_context::capture_current().is_err());
        assert!(try_handle_ws_telemetry_message_fast(
            &telemetry("owner-A:epoch-1", 7.),
            notifications,
            archive,
            unread
        ));
        assert_eq!(TELEMETRY_QUEUE.lock().unwrap().len(), 1);
        (
            GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed),
            *SEED_EPOCH.read(),
        )
    });
    receive_reset_test_frame(
        &dom,
        serde_json::json!({"ty":"DashboardReset","epoch_scope":"mode","policy_epoch":"owner-A:epoch-1"}),
        archive,
    );
    dom.in_scope(ScopeId::ROOT, || {
        assert_eq!(
            GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed),
            before.0 + 1
        );
        assert_eq!(*SEED_EPOCH.read(), before.1 + 1);
        assert!(TELEMETRY_QUEUE.lock().unwrap().is_empty());
        assert_eq!(
            archive.read()[0].id,
            77,
            "mode-scoped display reset preserves immutable archives"
        );
    });
    current.policy_epoch = Some("owner-A:epoch-2".into());
    current.admissions_open = true;
    server.set(&current);
    mode_get(&dom).await;
    let before = dom.in_scope(ScopeId::ROOT, || {
        assert!(try_handle_ws_telemetry_message_fast(
            &telemetry("owner-A:epoch-2", 9.),
            notifications,
            archive,
            unread
        ));
        assert_eq!(TELEMETRY_QUEUE.lock().unwrap().len(), 1);
        (
            GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed),
            *SEED_EPOCH.read(),
        )
    });
    for bad in [
        serde_json::json!({"ty":"DashboardReset","epoch_scope":"mode","policy_epoch":"owner-A:epoch-1"}),
        serde_json::json!({"ty":"DashboardReset"}),
        serde_json::json!({"ty":"DashboardReset","epoch_scope":"independent"}),
        serde_json::json!({"ty":"UnknownFutureReset","epoch_scope":"mode","policy_epoch":"owner-A:epoch-2"}),
    ] {
        receive_reset_test_frame(&dom, bad, archive);
        dom.in_scope(ScopeId::ROOT, || {
            assert_eq!(GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed), before.0);
            assert_eq!(*SEED_EPOCH.read(), before.1);
            assert_eq!(
                TELEMETRY_QUEUE.lock().unwrap().len(),
                1,
                "retired/unscoped/independent/unknown event cannot clear current data"
            );
            assert_eq!(archive.read()[0].id, 77);
        });
    }
    receive_reset_test_frame(
        &dom,
        serde_json::json!({"ty":"DashboardReset","epoch_scope":"mode","policy_epoch":"owner-A:epoch-2"}),
        archive,
    );
    dom.in_scope(ScopeId::ROOT, || {
        assert_eq!(
            GRAPH_HISTORY_GENERATION.load(Ordering::Relaxed),
            before.0 + 1
        );
        assert_eq!(*SEED_EPOCH.read(), before.1 + 1);
        assert!(TELEMETRY_QUEUE.lock().unwrap().is_empty());
        assert_eq!(archive.read()[0].id, 77);
    });
}

/// The station keeps the shared alert acknowledgements across restarts. An
/// acknowledgement this viewer remembers from before (another station, or a
/// station whose clock came back behind it) must not hide a new occurrence:
/// each connection starts from the station's own state, and acknowledgements
/// only move forward within a connection.
#[tokio::test(flavor = "current_thread")]
async fn each_connection_starts_from_the_station_alert_acknowledgements() {
    if !child("each_connection_starts_from_the_station_alert_acknowledgements") {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    let raw = mode_get_completion(&dom)
        .await
        .expect("actual owned loopback ModeGET success");
    let epoch = raw["policy_epoch"].as_str().unwrap().to_owned();
    let (acks, first) = dom.in_scope(ScopeId::ROOT, || {
        (
            (Signal::new(5_000i64), Signal::new(6_000i64)),
            ALERT_CONDITION_VIEW.write().begin_connection(),
        )
    });
    let read = |acks: (Signal<i64>, Signal<i64>)| {
        dom.in_scope(ScopeId::ROOT, || (*acks.0.read(), *acks.1.read()))
    };
    receive_alert_ack(&dom, &epoch, first, acks, 1_000, 1_500);
    assert_eq!(
        read(acks),
        (1_000, 1_500),
        "the station's state replaces older remembered acknowledgements"
    );
    receive_alert_ack(&dom, &epoch, first, acks, 900, 900);
    assert_eq!(
        read(acks),
        (1_000, 1_500),
        "within a connection acknowledgements never move back"
    );
    receive_alert_ack(&dom, &epoch, first, acks, 2_000, 2_500);
    assert_eq!(read(acks), (2_000, 2_500));
    let second = dom.in_scope(ScopeId::ROOT, || {
        ALERT_CONDITION_VIEW.write().begin_connection()
    });
    receive_alert_ack(&dom, &epoch, second, acks, 1_200, 1_300);
    assert_eq!(
        read(acks),
        (1_200, 1_300),
        "a reconnect starts from the station again"
    );
}

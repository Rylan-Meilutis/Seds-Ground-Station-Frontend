//! WebSocket supervisor, the local station link and the wasm connection.
use super::*;

// ---------------------------------------------------------
// WebSocket supervisor (reconnect loop) — both platforms
// ---------------------------------------------------------
#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) async fn connect_ws_supervisor(
    epoch: u64,
    warnings: Signal<Vec<AlertMsg>>,
    errors: Signal<Vec<AlertMsg>>,
    ack_warning_ts: Signal<i64>,
    ack_error_ts: Signal<i64>,
    remote_alert_acks_enabled: Signal<bool>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    action_policy: Signal<ActionPolicyMsg>,
    recording_status: Signal<RecordingStatusMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    network_time: Signal<Option<NetworkTimeSync>>,
    launch_clock: Signal<Option<LaunchClockMsg>>,
    network_topology: Signal<NetworkTopologyMsg>,
    warning_event_counter: Signal<u64>,
    error_event_counter: Signal<u64>,
    flight_state: Signal<FlightState>,
    board_status: Signal<Vec<BoardStatusEntry>>,
    rocket_gps: Signal<Option<(f64, f64)>>,
    rocket_gps_altitude_m: Signal<Option<f64>>,
    user_gps: Signal<Option<(f64, f64)>>,
    user_gps_altitude_m: Signal<Option<f64>>,
    layout_config: Signal<Option<LayoutConfig>>,
    layout_loading: Signal<bool>,
    layout_error: Signal<Option<String>>,
    layout_error_dismissed: Signal<Option<String>>,
    layout_request_base: Signal<String>,
    calibration_has_sensors: Signal<Option<bool>>,
    calibration_request_base: Signal<String>,
    alive: Arc<AtomicBool>,
) -> Result<(), String> {
    let mut notifications = notifications;
    let mut notification_history = notification_history;
    let mut unread_notification_ids = unread_notification_ids;

    if *WS_EPOCH.read() != epoch {
        return Ok(());
    }

    // The connection's station is chosen here, once: a local station (demo,
    // replay file) feeds the same message handlers below; otherwise the
    // station's socket, unchanged.
    if let Some(station) = station_link::local() {
        return connect_local_station(
            epoch,
            station,
            warnings,
            errors,
            ack_warning_ts,
            ack_error_ts,
            remote_alert_acks_enabled,
            notifications,
            notification_history,
            message_history,
            dismissed_notifications,
            unread_notification_ids,
            action_policy,
            recording_status,
            fill_targets,
            network_time,
            launch_clock,
            network_topology,
            warning_event_counter,
            error_event_counter,
            flight_state,
            board_status,
            rocket_gps,
            rocket_gps_altitude_m,
            user_gps,
            user_gps_altitude_m,
            layout_config,
            layout_loading,
            layout_error,
            layout_error_dismissed,
            layout_request_base,
            calibration_has_sensors,
            calibration_request_base,
            alive,
        )
        .await;
    }

    log!("[WS] supervisor starting connection (epoch={epoch})");
    #[cfg(not(target_arch = "wasm32"))]
    let mut last_station_sweep = std::time::Instant::now() - std::time::Duration::from_secs(5);

    loop {
        if !alive.load(Ordering::Relaxed) {
            break;
        }
        if *WS_EPOCH.read() != epoch {
            break;
        }

        let res = {
            #[cfg(target_arch = "wasm32")]
            {
                connect_ws_once_wasm(
                    epoch,
                    warnings,
                    errors,
                    ack_warning_ts,
                    ack_error_ts,
                    remote_alert_acks_enabled,
                    notifications,
                    notification_history,
                    message_history,
                    dismissed_notifications,
                    unread_notification_ids,
                    action_policy,
                    recording_status,
                    fill_targets,
                    network_time,
                    launch_clock,
                    network_topology,
                    warning_event_counter,
                    error_event_counter,
                    flight_state,
                    board_status,
                    rocket_gps,
                    rocket_gps_altitude_m,
                    user_gps,
                    user_gps_altitude_m,
                    layout_config,
                    layout_loading,
                    layout_error,
                    layout_error_dismissed,
                    layout_request_base,
                    calibration_has_sensors,
                    calibration_request_base,
                    alive.clone(),
                )
                .await
            }

            #[cfg(not(target_arch = "wasm32"))]
            {
                connect_ws_once_native(
                    epoch,
                    warnings,
                    errors,
                    ack_warning_ts,
                    ack_error_ts,
                    remote_alert_acks_enabled,
                    notifications,
                    notification_history,
                    message_history,
                    dismissed_notifications,
                    unread_notification_ids,
                    action_policy,
                    recording_status,
                    fill_targets,
                    network_time,
                    launch_clock,
                    network_topology,
                    warning_event_counter,
                    error_event_counter,
                    flight_state,
                    board_status,
                    rocket_gps,
                    rocket_gps_altitude_m,
                    user_gps,
                    user_gps_altitude_m,
                    layout_config,
                    layout_loading,
                    layout_error,
                    layout_error_dismissed,
                    layout_request_base,
                    calibration_has_sensors,
                    calibration_request_base,
                    alive.clone(),
                )
                .await
            }
        };

        if !alive.load(Ordering::Relaxed) {
            break;
        }
        if *WS_EPOCH.read() != epoch {
            break;
        }

        if let Err(e) = res
            && alive.load(Ordering::Relaxed)
        {
            note_ws_connection_notification(
                &mut notifications,
                &mut notification_history,
                &mut unread_notification_ids,
                &auth_ws_url(&UrlConfig::base_ws()),
                &e,
            );
            log!("[WS] connect error: {e}");
        }

        #[cfg(not(target_arch = "wasm32"))]
        if last_station_sweep.elapsed() >= std::time::Duration::from_secs(5) {
            last_station_sweep = std::time::Instant::now();
            if let Some(mut session) = auth::current_session()
                && let Some((base, status)) =
                    crate::native_station::find(&session, UrlConfig::_skip_tls_verify()).await
                && alive.load(Ordering::Relaxed)
                && *WS_EPOCH.read() == epoch
            {
                let skip_tls = UrlConfig::_skip_tls_verify();
                UrlConfig::_set_skip_tls_verify_for_base(&base, skip_tls);
                auth::init_from_storage(&base);
                session.session = status;
                auth::set_current_session(session);
                UrlConfig::set_base_url_and_persist(base);
                clear_and_reconnect_after_connect();
                break;
            }
        }

        let reconnect_delay_ms = if dashboard_page_visible() { 250 } else { 1_500 };

        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(reconnect_delay_ms).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_millis(reconnect_delay_ms as u64)).await;
    }

    Ok(())
}

/// The live connection to a local station (demo, replay file): its frames go
/// through the same handlers as a station socket's, commands go to the local
/// station, which answers them itself. Runs until the dashboard reconnects
/// (a new epoch, e.g. after a seek) or unmounts.
#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) async fn connect_local_station(
    epoch: u64,
    station: std::rc::Rc<local_station::LocalStation>,
    warnings: Signal<Vec<AlertMsg>>,
    errors: Signal<Vec<AlertMsg>>,
    ack_warning_ts: Signal<i64>,
    ack_error_ts: Signal<i64>,
    remote_alert_acks_enabled: Signal<bool>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    action_policy: Signal<ActionPolicyMsg>,
    recording_status: Signal<RecordingStatusMsg>,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    network_time: Signal<Option<NetworkTimeSync>>,
    launch_clock: Signal<Option<LaunchClockMsg>>,
    network_topology: Signal<NetworkTopologyMsg>,
    warning_event_counter: Signal<u64>,
    error_event_counter: Signal<u64>,
    flight_state: Signal<FlightState>,
    board_status: Signal<Vec<BoardStatusEntry>>,
    rocket_gps: Signal<Option<(f64, f64)>>,
    rocket_gps_altitude_m: Signal<Option<f64>>,
    user_gps: Signal<Option<(f64, f64)>>,
    user_gps_altitude_m: Signal<Option<f64>>,
    layout_config: Signal<Option<LayoutConfig>>,
    layout_loading: Signal<bool>,
    layout_error: Signal<Option<String>>,
    layout_error_dismissed: Signal<Option<String>>,
    layout_request_base: Signal<String>,
    calibration_has_sensors: Signal<Option<bool>>,
    calibration_request_base: Signal<String>,
    alive: Arc<AtomicBool>,
) -> Result<(), String> {
    use futures_util::StreamExt;
    let ws_url = station_link::LOCAL_BASE.to_string();
    let condition_connection = ALERT_CONDITION_VIEW.write().begin_connection();
    let (tx, mut commands) = futures_channel::mpsc::unbounded::<QueuedCommand>();
    #[cfg(target_arch = "wasm32")]
    {
        *WS_SENDER.write() = Some(WsSender {
            ws: None,
            local: Some(tx),
        });
        queue_ws_open_event(epoch, ws_url.clone());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // The native sender is a tokio channel; forward it to this loop.
        let (native_tx, mut native_rx) = tokio::sync::mpsc::unbounded_channel::<QueuedCommand>();
        *WS_SENDER.write() = Some(WsSender { tx: native_tx });
        spawn(async move {
            while let Some(queued) = native_rx.recv().await {
                if tx.unbounded_send(queued).is_err() {
                    break;
                }
            }
        });
        let (mut popups, mut history, mut unread) =
            (notifications, notification_history, unread_notification_ids);
        note_ws_connected_and_restore_data_flow(
            ws_url.clone(),
            epoch,
            &mut popups,
            &mut history,
            &mut unread,
        );
        refresh_flight_state_after_ws_reconnect(flight_state, epoch);
        refresh_layout_after_ws_reconnect(
            layout_config,
            layout_loading,
            layout_error,
            layout_error_dismissed,
            layout_request_base,
            calibration_has_sensors,
            calibration_request_base,
            action_policy,
        );
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (
        notifications,
        notification_history,
        unread_notification_ids,
        flight_state,
    );
    #[cfg(target_arch = "wasm32")]
    let _ = (
        warnings,
        errors,
        ack_warning_ts,
        ack_error_ts,
        remote_alert_acks_enabled,
        message_history,
        dismissed_notifications,
        recording_status,
        fill_targets,
        network_time,
        launch_clock,
        network_topology,
        warning_event_counter,
        error_event_counter,
        board_status,
        rocket_gps,
        rocket_gps_altitude_m,
        user_gps,
        user_gps_altitude_m,
        layout_config,
        layout_loading,
        layout_error,
        layout_error_dismissed,
        layout_request_base,
        calibration_has_sensors,
        calibration_request_base,
        action_policy,
    );
    station.connected();
    log!("[WS] local station connected (epoch={epoch})");
    while alive.load(Ordering::Relaxed)
        && *WS_EPOCH.peek() == epoch
        && station_link::local().is_some_and(|s| std::rc::Rc::ptr_eq(&s, &station))
    {
        // Hidden page: the demo or replay holds still (no simulation, no
        // frames, no timer) until it shows, then carries on from there.
        if !crate::telemetry_dashboard::live_diagrams::pace::page_visible() {
            let held = station.hold_hidden(current_wallclock_ms());
            let woke = futures_util::future::select(
                Box::pin(crate::telemetry_dashboard::live_diagrams::pace::until_visible()),
                commands.next(),
            )
            .await;
            match woke {
                futures_util::future::Either::Right((Some(queued), _))
                    if queued.owner.is_current() =>
                {
                    station.command(&queued.wire)
                }
                futures_util::future::Either::Right((None, waiting)) => waiting.await,
                _ => {}
            }
            if held {
                station.resume_shown(current_wallclock_ms());
            }
            continue;
        }
        while let Ok(queued) = commands.try_recv() {
            if queued.owner.is_current() {
                station.command(&queued.wire);
            }
        }
        for frame in station.frames(current_wallclock_ms()) {
            LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
            #[cfg(target_arch = "wasm32")]
            if !queue_live_telemetry_from_ws_message(&frame) {
                queue_ws_message_event(epoch, condition_connection, frame);
            }
            #[cfg(not(target_arch = "wasm32"))]
            handle_ws_message(
                &frame,
                condition_connection,
                warnings,
                errors,
                ack_warning_ts,
                ack_error_ts,
                remote_alert_acks_enabled,
                notifications,
                notification_history,
                message_history,
                dismissed_notifications,
                unread_notification_ids,
                action_policy,
                recording_status,
                fill_targets,
                network_time,
                launch_clock,
                network_topology,
                warning_event_counter,
                error_event_counter,
                flight_state,
                board_status,
                rocket_gps,
                rocket_gps_altitude_m,
                user_gps,
                user_gps_altitude_m,
            );
        }
        let tick = futures_util::future::select(
            commands.next(),
            Box::pin(async {
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(100).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }),
        )
        .await;
        if let futures_util::future::Either::Left((Some(queued), _)) = tick
            && queued.owner.is_current()
        {
            station.command(&queued.wire);
        }
    }
    if *WS_EPOCH.peek() == epoch {
        *WS_SENDER.write() = None;
    }
    ALERT_CONDITION_VIEW
        .write()
        .disconnect(condition_connection);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) async fn connect_ws_once_wasm(
    epoch: u64,
    _warnings: Signal<Vec<AlertMsg>>,
    _errors: Signal<Vec<AlertMsg>>,
    _ack_warning_ts: Signal<i64>,
    _ack_error_ts: Signal<i64>,
    _remote_alert_acks_enabled: Signal<bool>,
    _notifications: Signal<Vec<PersistentNotification>>,
    _notification_history: Signal<Vec<PersistentNotification>>,
    _message_history: Signal<Vec<PersistentNotification>>,
    _dismissed_notifications: Signal<Vec<DismissedNotification>>,
    _unread_notification_ids: Signal<Vec<u64>>,
    _action_policy: Signal<ActionPolicyMsg>,
    _recording_status: Signal<RecordingStatusMsg>,
    _fill_targets: Signal<Option<FillTargetsConfig>>,
    _network_time: Signal<Option<NetworkTimeSync>>,
    _launch_clock: Signal<Option<LaunchClockMsg>>,
    _network_topology: Signal<NetworkTopologyMsg>,
    _warning_event_counter: Signal<u64>,
    _error_event_counter: Signal<u64>,
    _flight_state: Signal<FlightState>,
    _board_status: Signal<Vec<BoardStatusEntry>>,
    _rocket_gps: Signal<Option<(f64, f64)>>,
    _rocket_gps_altitude_m: Signal<Option<f64>>,
    _user_gps: Signal<Option<(f64, f64)>>,
    _user_gps_altitude_m: Signal<Option<f64>>,
    _layout_config: Signal<Option<LayoutConfig>>,
    _layout_loading: Signal<bool>,
    _layout_error: Signal<Option<String>>,
    _layout_error_dismissed: Signal<Option<String>>,
    _layout_request_base: Signal<String>,
    _calibration_has_sensors: Signal<Option<bool>>,
    _calibration_request_base: Signal<String>,
    alive: Arc<AtomicBool>,
) -> Result<(), String> {
    use futures_channel::oneshot;
    use js_sys::Reflect;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;
    use wasm_bindgen::closure::Closure;
    use web_sys::{CloseEvent, ErrorEvent, Event, MessageEvent, WebSocket};

    if !alive.load(Ordering::Relaxed) {
        return Ok(());
    }

    let condition_connection = ALERT_CONDITION_VIEW.write().begin_connection();
    let base_ws = UrlConfig::base_ws();
    let ws_url = auth_ws_url(&base_ws);

    log!(
        "[WS] connecting to {} (epoch={epoch})",
        network_metrics::redact_ws_url_for_display(&ws_url)
    );

    let ws = WebSocket::new(&ws_url).map_err(|_| "failed to create websocket".to_string())?;
    let last_activity_ms = std::rc::Rc::new(std::cell::Cell::new(monotonic_now_ms()));

    *WS_RAW.write() = Some(ws.clone());
    *WS_SENDER.write() = Some(WsSender {
        ws: Some(ws.clone()),
        local: None,
    });

    let (closed_tx, closed_rx) = oneshot::channel::<()>();
    let closed_tx = std::rc::Rc::new(std::cell::RefCell::new(Some(closed_tx)));
    // Own callbacks for this connection, then detach and drop them on teardown.
    let onopen;
    let onmessage;
    let onerror;
    let onclose;

    {
        let last_activity_ms = last_activity_ms.clone();
        let ws_url_for_open = ws_url.clone();
        onopen = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            last_activity_ms.set(monotonic_now_ms());
            log!("[WS] open");
            queue_ws_open_event(epoch, ws_url_for_open.clone());
        });
        ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    }

    {
        let alive_for_message = alive.clone();
        let last_activity_ms = last_activity_ms.clone();
        onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            if !alive_for_message.load(Ordering::Relaxed) || *WS_EPOCH.read() != epoch {
                return;
            }
            last_activity_ms.set(monotonic_now_ms());
            LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
            // Pushed status routes go straight to their store, so they stay
            // current even while a hidden page's runtime pump is throttled.
            if let Some(s) = e.data().as_string()
                && !queue_live_telemetry_from_ws_message(&s)
                && !status_push::handle_message(&s, epoch)
            {
                queue_ws_message_event(epoch, condition_connection, s);
            }
        });
        ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    }

    {
        let closed_tx = closed_tx.clone();
        let alive_for_error = alive.clone();
        onerror = Closure::<dyn FnMut(ErrorEvent)>::new(move |e: ErrorEvent| {
            if !alive_for_error.load(Ordering::Relaxed) {
                return;
            }
            let message = Reflect::get(e.as_ref(), &JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "websocket error event".to_string());
            log!("[WS] error: {message}");
            if let Some(tx) = closed_tx.borrow_mut().take() {
                let _ = tx.send(());
            }
        });
        ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));
    }

    {
        let closed_tx = closed_tx.clone();
        let alive_for_close = alive.clone();
        onclose = Closure::<dyn FnMut(CloseEvent)>::new(move |e: CloseEvent| {
            if !alive_for_close.load(Ordering::Relaxed) {
                return;
            }
            log!("[WS] close code={} reason='{}'", e.code(), e.reason());
            if let Some(tx) = closed_tx.borrow_mut().take() {
                let _ = tx.send(());
            }
        });
        ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    }

    // Declared after callbacks: cancellation detaches JS handlers before Rust
    // closures are dropped, including component unmount and epoch replacement.
    let _socket_cleanup = WebSocketCleanup(ws.clone());
    futures_util::pin_mut!(closed_rx);

    loop {
        if !alive.load(Ordering::Relaxed) {
            let _ = ws.close();
            break;
        }
        if *WS_EPOCH.read() != epoch {
            let _ = ws.close();
            break;
        }

        let done = futures_util::future::select(
            &mut closed_rx,
            gloo_timers::future::TimeoutFuture::new(2_000),
        )
        .await;

        match done {
            futures_util::future::Either::Left((_closed, _timeout)) => break,
            futures_util::future::Either::Right((_timeout, _closed)) => {
                let ready_state = ws.ready_state();
                // The backend emits network time every second even with no
                // telemetry. OPEN alone does not mean the connection is alive.
                if ws_activity_expired(monotonic_now_ms() - last_activity_ms.get()) {
                    log!("[WS] activity timeout; reconnecting and reseeding");
                    break;
                }
                if ready_state == WebSocket::CLOSING || ready_state == WebSocket::CLOSED {
                    log!("[WS] websocket ready_state transitioned to {}", ready_state);
                    let _ = ws.close();
                    break;
                }
            }
        }
    }

    ws.set_onopen(None);
    ws.set_onmessage(None);
    ws.set_onerror(None);
    ws.set_onclose(None);
    let _ = ws.close();
    drop((onopen, onmessage, onerror, onclose));
    if *WS_EPOCH.read() == epoch {
        note_ws_connection_state(
            false,
            ws_url,
            Some("websocket closed or stalled".to_string()),
            epoch,
        );
        *WS_SENDER.write() = None;
        *WS_RAW.write() = None;
    }

    ALERT_CONDITION_VIEW
        .write()
        .disconnect(condition_connection);
    Err("websocket closed".to_string())
}

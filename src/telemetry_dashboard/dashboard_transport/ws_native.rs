//! Native WebSocket connection and TLS connectors.
use super::*;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn insecure_rustls_connector() -> Result<tokio_tungstenite::Connector, String> {
    #[cfg(target_os = "windows")]
    {
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .build()
            .map_err(|e| format!("native-tls connector build failed: {e}"))?;
        return Ok(tokio_tungstenite::Connector::NativeTls(connector));
    }

    #[cfg(not(target_os = "windows"))]
    {
        #[derive(Debug)]
        struct NoCertificateVerification(std::sync::Arc<rustls::crypto::CryptoProvider>);

        impl rustls::client::danger::ServerCertVerifier for NoCertificateVerification {
            fn verify_server_cert(
                &self,
                _end_entity: &rustls::pki_types::CertificateDer<'_>,
                _intermediates: &[rustls::pki_types::CertificateDer<'_>],
                _server_name: &rustls::pki_types::ServerName<'_>,
                _ocsp_response: &[u8],
                _now: rustls::pki_types::UnixTime,
            ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
                Ok(rustls::client::danger::ServerCertVerified::assertion())
            }

            fn verify_tls12_signature(
                &self,
                message: &[u8],
                cert: &rustls::pki_types::CertificateDer<'_>,
                dss: &rustls::DigitallySignedStruct,
            ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
            {
                rustls::crypto::verify_tls12_signature(
                    message,
                    cert,
                    dss,
                    &self.0.signature_verification_algorithms,
                )
            }

            fn verify_tls13_signature(
                &self,
                message: &[u8],
                cert: &rustls::pki_types::CertificateDer<'_>,
                dss: &rustls::DigitallySignedStruct,
            ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
            {
                rustls::crypto::verify_tls13_signature(
                    message,
                    cert,
                    dss,
                    &self.0.signature_verification_algorithms,
                )
            }

            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                self.0.signature_verification_algorithms.supported_schemes()
            }
        }

        let provider = rustls::crypto::CryptoProvider::get_default()
            .cloned()
            .ok_or_else(|| "rustls default crypto provider is not set".to_string())?;

        // The explicit provider form; rustls 0.23.49 deprecates the implicit builder().
        let config = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|e| format!("rustls protocol versions: {e}"))?
            .dangerous()
            .with_custom_certificate_verifier(std::sync::Arc::new(NoCertificateVerification(
                provider,
            )))
            .with_no_client_auth();

        Ok(tokio_tungstenite::Connector::Rustls(std::sync::Arc::new(
            config,
        )))
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
pub(crate) fn platform_rustls_connector() -> Result<tokio_tungstenite::Connector, String> {
    use rustls_platform_verifier::ConfigVerifierExt;
    let tls_config = rustls::ClientConfig::with_platform_verifier()
        .map_err(|e| format!("platform TLS verifier setup failed: {e}"))?;
    Ok(tokio_tungstenite::Connector::Rustls(std::sync::Arc::new(
        tls_config,
    )))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
pub(in crate::telemetry_dashboard) async fn connect_ws_once_native(
    epoch: u64,
    warnings: Signal<Vec<AlertMsg>>,
    errors: Signal<Vec<AlertMsg>>,
    ack_warning_ts: Signal<i64>,
    ack_error_ts: Signal<i64>,
    remote_alert_acks_enabled: Signal<bool>,
    mut notifications: Signal<Vec<PersistentNotification>>,
    mut notification_history: Signal<Vec<PersistentNotification>>,
    message_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    mut unread_notification_ids: Signal<Vec<u64>>,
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
    use futures_util::{SinkExt, StreamExt};
    use tokio::time::{Duration, timeout};
    use tokio_tungstenite::tungstenite::Message;

    if !alive.load(Ordering::Relaxed) {
        return Ok(());
    }
    if *WS_EPOCH.read() != epoch {
        return Ok(());
    }

    let condition_connection = ALERT_CONDITION_VIEW.write().begin_connection();
    let base_ws = UrlConfig::base_ws();
    let owner = native_session::Owner::new(epoch, base_ws.clone(), auth::current_token());
    let owns_session = || {
        owner.is_current(
            alive.load(Ordering::Relaxed),
            *WS_EPOCH.peek(),
            &UrlConfig::base_ws(),
            auth::current_token().as_deref(),
        )
    };
    let ws_url = auth_ws_url(&base_ws);

    log!(
        "[WS] connecting to {} (epoch={epoch})",
        network_metrics::redact_ws_url_for_display(&ws_url)
    );

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<QueuedCommand>();
    *WS_SENDER.write() = Some(WsSender { tx });
    let connect_timeout = native_ws_connect_timeout();
    let connect_result = native_session::await_owned(
        timeout(connect_timeout, async {
            if UrlConfig::_skip_tls_verify() && ws_url.starts_with("wss://") {
                let tls = insecure_rustls_connector()
                    .map_err(|e| format!("[WS] rustls connector build failed: {e}"))?;
                tokio_tungstenite::connect_async_tls_with_config(
                    ws_url.as_str(),
                    None,
                    false,
                    Some(tls),
                )
                .await
                .map_err(|e| format!("[WS] connect failed: {e}"))
            } else if ws_url.starts_with("wss://") {
                #[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
                {
                    let tls = platform_rustls_connector()
                        .map_err(|e| format!("[WS] platform rustls connector build failed: {e}"))?;
                    tokio_tungstenite::connect_async_tls_with_config(
                        ws_url.as_str(),
                        None,
                        false,
                        Some(tls),
                    )
                    .await
                    .map_err(|e| format!("[WS] connect failed: {e}"))
                }
                #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
                {
                    tokio_tungstenite::connect_async(ws_url.as_str())
                        .await
                        .map_err(|e| format!("[WS] connect failed: {e}"))
                }
            } else {
                tokio_tungstenite::connect_async(ws_url.as_str())
                    .await
                    .map_err(|e| format!("[WS] connect failed: {e}"))
            }
        }),
        &owns_session,
    )
    .await;
    // The sender is public since before the connect: a press may be queued.
    if !matches!(connect_result, Some(Ok(Ok(_)))) {
        abort_press::lost_with_queue(&mut rx);
    }
    let Some(connect_result) = connect_result else {
        return Ok(());
    };

    let mut ws_stream = match connect_result {
        Ok(Ok((stream, _response))) => stream,
        Ok(Err(err)) => {
            if owns_session() {
                *WS_SENDER.write() = None;
            }
            return Err(err);
        }
        Err(_) => {
            if owns_session() {
                *WS_SENDER.write() = None;
            }
            return Err(format!(
                "[WS] connect timed out after {}s",
                connect_timeout.as_secs()
            ));
        }
    };

    note_ws_connected_and_restore_data_flow(
        ws_url.clone(),
        epoch,
        &mut notifications,
        &mut notification_history,
        &mut unread_notification_ids,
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

    enum NativeWsEvent {
        Incoming(
            Option<
                Result<
                    tokio_tungstenite::tungstenite::Message,
                    tokio_tungstenite::tungstenite::Error,
                >,
            >,
        ),
        Outgoing(Option<Box<QueuedCommand>>),
    }

    let mut last_activity = std::time::Instant::now();
    while owns_session() {
        if ws_activity_expired(last_activity.elapsed().as_secs_f64() * 1000.0) {
            log!("[WS] activity timeout; reconnecting and reseeding");
            break;
        }
        let event = native_session::await_owned(
            timeout(Duration::from_millis(250), async {
                tokio::select! {
                    outgoing = rx.recv() => NativeWsEvent::Outgoing(outgoing.map(Box::new)),
                    incoming = ws_stream.next() => NativeWsEvent::Incoming(incoming),
                }
            }),
            &owns_session,
        )
        .await;

        // The selected frame/command belongs to the captured session, never
        // whichever station or authentication happens to be current now.
        if !owns_session() {
            if let Some(Ok(NativeWsEvent::Outgoing(Some(queued)))) = event {
                abort_press::lost_in_connection(&queued.owner, false);
            }
            break;
        }
        let Some(event) = event else {
            break;
        };
        let Ok(next_event) = event else {
            continue;
        };
        if matches!(&next_event, NativeWsEvent::Incoming(Some(Ok(_)))) {
            last_activity = std::time::Instant::now();
            LAST_WS_ACTIVITY_MONO_MS.store(monotonic_now_ms() as i64, Ordering::Relaxed);
        }

        match next_event {
            NativeWsEvent::Outgoing(Some(queued)) => {
                if !queued.owner.is_current() {
                    abort_press::lost_in_connection(&queued.owner, false);
                    continue;
                }
                let QueuedCommand { owner, wire } = *queued;
                if !matches!(
                    native_session::await_owned(
                        timeout(
                            Duration::from_secs(5),
                            ws_stream.send(Message::Text(wire.into()))
                        ),
                        || owns_session() && owner.is_current()
                    )
                    .await,
                    Some(Ok(Ok(())))
                ) {
                    log!("[WS] write failed or timed out; command will not be replayed");
                    abort_press::lost_in_connection(&owner, true);
                    break;
                }
            }
            NativeWsEvent::Outgoing(None) => break,
            NativeWsEvent::Incoming(Some(Ok(Message::Text(s)))) => {
                handle_ws_message(
                    &s,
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
            NativeWsEvent::Incoming(Some(Ok(Message::Ping(payload)))) => {
                if !matches!(
                    native_session::await_owned(
                        timeout(
                            Duration::from_secs(5),
                            ws_stream.send(Message::Pong(payload))
                        ),
                        &owns_session
                    )
                    .await,
                    Some(Ok(Ok(())))
                ) {
                    log!("[WS] pong failed or timed out");
                    break;
                }
            }
            NativeWsEvent::Incoming(Some(Ok(Message::Close(_)))) => break,
            NativeWsEvent::Incoming(Some(Ok(_))) => {}
            NativeWsEvent::Incoming(Some(Err(e))) => {
                log!("{}", ws_read_end_log_line(&e.to_string()));
                break;
            }
            NativeWsEvent::Incoming(None) => break,
        }
    }

    // Commands still in the queue go down with this connection; from here on a
    // press finds it closed and says so itself.
    abort_press::lost_with_queue(&mut rx);

    // Retired work must neither clear a replacement sender nor report a
    // connection failure against the newly selected station/authentication.
    if !owns_session() {
        return Ok(());
    }
    note_ws_connection_state(false, ws_url, Some("websocket closed".to_string()), epoch);
    *WS_SENDER.write() = None;

    ALERT_CONDITION_VIEW
        .write()
        .disconnect(condition_connection);
    Err("websocket closed".to_string())
}

/// A stream that ends without TLS close_notify is the station or the path
/// dropping the connection (Pi rebooted, WireGuard peer gone): an ordinary
/// disconnect that the supervisor reconnects from, logged at debug level.
pub(in crate::telemetry_dashboard) fn ws_read_end_log_line(error: &str) -> String {
    if error.to_ascii_lowercase().contains("close_notify") {
        "[debug] [WS] station closed the stream without TLS close_notify; reconnecting".into()
    } else {
        format!("[WS] read error: {error}")
    }
}

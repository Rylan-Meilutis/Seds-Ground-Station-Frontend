//! HTTP GET/POST helpers, native timeouts and alert acknowledgement.
use super::*;

// ---------- HTTP helpers ----------
pub(crate) fn http_get_json<T: serde::de::DeserializeOwned + 'static>(
    path: &str,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    http_get_json_captured(
        path,
        recording_download::ExportOwner::capture_observer_selected(|| true),
    )
}

/// Same existing GET algorithm with an immutable caller-owned auth/base context.
/// This never captures a replacement owner after a neutral operation has begun.
pub(crate) fn http_get_json_captured<T: serde::de::DeserializeOwned + 'static>(
    path: &str,
    owner: Result<std::rc::Rc<recording_download::ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    let request = http_get_json_classified(path, owner, None);
    async move { request.await.map_err(|error| error.message) }
}

/// Preserve the read failure classification for views that can display a previous response.
pub(in crate::telemetry_dashboard) fn http_get_json_classified<
    T: serde::de::DeserializeOwned + 'static,
>(
    path: &str,
    owner: Result<std::rc::Rc<recording_download::ExportOwner>, String>,
    failure_message: Option<recording_download::HttpFailureMessage>,
) -> impl std::future::Future<Output = Result<T, recording_download::SavedJsonError>> + 'static + use<T>
{
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let request = owner
        .as_ref()
        .map(|owner| {
            recording_download::saved_json_classified::<T>(&path, owner.clone(), failure_message)
        })
        .map_err(Clone::clone);
    async move {
        let owner = owner?;
        let request = request?;
        let started = monotonic_now_ms();
        #[cfg(not(target_arch = "wasm32"))]
        let result = request.await;
        #[cfg(target_arch = "wasm32")]
        let result = {
            let timeout = if long_running_route(&path) {
                300_000
            } else {
                15_000
            };
            let fetch = Box::pin(request);
            match futures_util::future::select(
                fetch,
                Box::pin(gloo_timers::future::TimeoutFuture::new(timeout)),
            )
            .await
            {
                futures_util::future::Either::Left((result, _)) => result,
                futures_util::future::Either::Right(_) => Err(recording_download::SavedJsonError {
                    message: format!("HTTP GET {path} timed out"),
                    transient: true,
                }),
            }
        };
        owner.check()?;
        note_http_rtt_ms(monotonic_now_ms() - started);
        result
    }
}

/// History and report downloads stream thousands of rows and get the long
/// timeout. Matched on the route without its query: the dashboard always asks
/// for `/api/recent?display=true&max_rows=…`, which an exact-path match missed,
/// leaving the reseed on the 8 s default that a slow WireGuard link exceeds
/// mid-body ("response body read failed … TimedOut").
pub(in crate::telemetry_dashboard) fn long_running_route(path: &str) -> bool {
    let route = path.split('?').next().unwrap_or(path);
    route == "/api/recent" || route == "/api/recordings/report"
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) fn native_http_timeouts(
    path: &str,
) -> (std::time::Duration, std::time::Duration) {
    if long_running_route(path) {
        let secs = std::env::var("GS_RECENT_HTTP_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(300)
            .clamp(15, 600);
        return (
            std::time::Duration::from_secs(10),
            std::time::Duration::from_secs(secs),
        );
    }

    (
        std::time::Duration::from_secs(8),
        std::time::Duration::from_secs(8),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) fn native_ws_connect_timeout() -> std::time::Duration {
    let secs = std::env::var("GS_WS_CONNECT_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(8)
        .clamp(3, 30);
    std::time::Duration::from_secs(secs)
}

pub(crate) fn http_post_json<B: Serialize, T: serde::de::DeserializeOwned + 'static>(
    path: &str,
    body: &B,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let owner = recording_download::ExportOwner::capture_observer_selected(|| true);
    station_settings_request::post_captured_independent(&path, body, owner)
}

/// A `DELETE` answered with JSON, with an owner captured now (like
/// `http_post_json`): an action of its own, never a mounted settings draft.
pub(crate) fn http_delete_json<T: serde::de::DeserializeOwned + 'static>(
    path: &str,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let owner = recording_download::ExportOwner::capture_observer_selected(|| true);
    station_settings_request::delete_captured_independent(&path, owner)
}

#[derive(Serialize)]
pub(in crate::telemetry_dashboard) struct AlertAckRequest {
    pub(in crate::telemetry_dashboard) warning_timestamp_ms: i64,
    pub(in crate::telemetry_dashboard) error_timestamp_ms: i64,
}

pub(in crate::telemetry_dashboard) fn post_remote_alert_ack(
    warning_timestamp_ms: i64,
    error_timestamp_ms: i64,
    owner: std::rc::Rc<recording_download::ExportOwner>,
) -> impl std::future::Future<Output = Result<(), String>> + 'static + use<> {
    let request = station_settings_request::post_captured::<_, AlertAckStateMsg>(
        "/api/alerts/ack",
        &AlertAckRequest {
            warning_timestamp_ms,
            error_timestamp_ms,
        },
        Ok(owner),
    );
    async move {
        let _ = request.await?;
        Ok(())
    }
}

pub(in crate::telemetry_dashboard) fn http_post_empty(
    path: &str,
) -> impl std::future::Future<Output = Result<(), String>> + 'static + use<> {
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let owner = recording_download::ExportOwner::capture_observer_selected(|| true);
    async move {
        let owner = owner?;
        owner.check()?;
        if let Some(reply) = station_link::request("POST", &path, None) {
            if !reply.ok() {
                return Err(format!(
                    "HTTP {}: {}",
                    reply.status,
                    reply.text().chars().take(200).collect::<String>()
                ));
            }
            return Ok(());
        }
        let base = if owner.base().is_empty() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                "http://localhost:3000".to_owned()
            }
            #[cfg(target_arch = "wasm32")]
            {
                web_sys::window()
                    .ok_or("Window unavailable")?
                    .location()
                    .origin()
                    .map_err(|_| "Origin unavailable")?
            }
        } else {
            owner.base().trim_end_matches('/').to_owned()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (status, text) = {
            let client = auth::build_native_http_client(
                owner.skip_tls(),
                std::time::Duration::from_secs(8),
                std::time::Duration::from_secs(8),
            )?;
            let mut request = client.post(format!("{base}{path}"));
            if let Some(token) = owner.token() {
                request = request.bearer_auth(token);
            }
            owner.check()?;
            let response = owner
                .wait(request.send())
                .await?
                .map_err(|e| e.to_string())?;
            let status = response.status().as_u16();
            let text = owner
                .wait(response.text())
                .await?
                .map_err(|e| e.to_string())?;
            (status, text)
        };
        #[cfg(target_arch = "wasm32")]
        let (status, text) = {
            let controller =
                web_sys::AbortController::new().map_err(|_| "Cancellation unavailable")?;
            let _cancel = HttpAbortOnDrop(controller.clone());
            let signal = controller.signal();
            let mut request = gloo_net::http::Request::post(&format!("{base}{path}"))
                .abort_signal(Some(&signal))
                .redirect(web_sys::RequestRedirect::Error);
            if let Some(token) = owner.token() {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            let send = async {
                let response = request.send().await.map_err(|e| e.to_string())?;
                let status = response.status();
                let text = response.text().await.map_err(|e| e.to_string())?;
                Ok::<_, String>((status, text))
            };
            match owner
                .wait(futures_util::future::select(
                    Box::pin(send),
                    Box::pin(gloo_timers::future::TimeoutFuture::new(8000)),
                ))
                .await?
            {
                futures_util::future::Either::Left((result, _)) => result?,
                futures_util::future::Either::Right(_) => {
                    return Err("Notification request timed out".into());
                }
            }
        };
        owner.check()?;
        if !(200..300).contains(&status) {
            return Err(format!(
                "HTTP {status}: {}",
                text.chars().take(200).collect::<String>()
            ));
        }
        Ok(())
    }
}

pub(in crate::telemetry_dashboard) fn dismiss_notification_remote(
    id: u64,
) -> impl std::future::Future<Output = Result<(), String>> + 'static + use<> {
    http_post_empty(&format!("/api/notifications/{id}/dismiss"))
}

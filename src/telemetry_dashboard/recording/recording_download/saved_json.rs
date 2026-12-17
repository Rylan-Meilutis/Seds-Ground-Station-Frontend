//! Saved JSON reads under the export owner.
use super::*;

pub(in crate::telemetry_dashboard) type HttpFailureMessage = fn(u16, &str) -> String;

#[derive(Clone, Copy)]
pub(in crate::telemetry_dashboard) struct ReadFailureText {
    pub http: HttpFailureMessage,
    pub invalid_json: Option<&'static str>,
}

pub(in crate::telemetry_dashboard) struct SavedJsonError {
    pub message: String,
    pub transient: bool,
}

impl SavedJsonError {
    pub(super) fn transport(message: String) -> Self {
        Self {
            message,
            transient: true,
        }
    }
}

impl From<String> for SavedJsonError {
    fn from(message: String) -> Self {
        Self {
            message,
            transient: false,
        }
    }
}

impl From<&str> for SavedJsonError {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

pub(in crate::telemetry_dashboard) fn saved_json<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
) -> impl std::future::Future<Output = Result<T, String>> + use<T> {
    let request = saved_json_classified(path, owner, None);
    async move { request.await.map_err(|error| error.message) }
}

pub(in crate::telemetry_dashboard) fn saved_json_classified<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    failure_message: Option<ReadFailureText>,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    // Capture synchronously, before the async function's first poll.
    let context = super::super::incoming_epoch::context_for_path(path, owner.has_ordinary_policy());
    saved_json_captured(path, owner, context, failure_message)
}

pub(in crate::telemetry_dashboard) fn saved_json_classified_in_context<
    T: serde::de::DeserializeOwned,
>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: super::super::incoming_epoch::ReadContext,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    saved_json_captured(path, owner, Ok(Some(context)), None)
}

pub(in crate::telemetry_dashboard) fn saved_json_in_context<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: super::super::incoming_epoch::ReadContext,
) -> impl std::future::Future<Output = Result<T, String>> + use<T> {
    let request = saved_json_captured(path, owner, Ok(Some(context)), None);
    async move { request.await.map_err(|error| error.message) }
}

pub(super) async fn read_wait<F: std::future::Future>(
    owner: &ExportOwner,
    context: Option<&super::super::incoming_epoch::ReadContext>,
    future: F,
) -> Result<F::Output, String> {
    match context {
        Some(context) => context.wait(owner, future).await,
        None => owner.wait(future).await,
    }
}

pub(super) fn saved_json_captured<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: Result<Option<super::super::incoming_epoch::ReadContext>, String>,
    failure_message: Option<ReadFailureText>,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    let request = saved_response_captured(path, owner, context);
    async move {
        let StationReply {
            status,
            text,
            local,
        } = request.await?;
        if !(200..300).contains(&status) {
            let message = match failure_message {
                Some(format) => (format.http)(status, &text),
                None if local => text.chars().take(300).collect(),
                None => format!(
                    "Export request failed ({status}): {}",
                    text.chars().take(200).collect::<String>()
                ),
            };
            return Err(SavedJsonError {
                message,
                transient: !local && temporary_http_status(status),
            });
        }
        serde_json::from_str(&text).map_err(|error| {
            SavedJsonError::from(
                failure_message
                    .and_then(|format| format.invalid_json)
                    .map(str::to_owned)
                    .unwrap_or_else(|| error.to_string()),
            )
        })
    }
}

pub(in crate::telemetry_dashboard) struct StationReply {
    pub status: u16,
    pub text: String,
    local: bool,
}

/// Some metadata routes on older stations return the app shell instead of JSON.
pub(in crate::telemetry_dashboard) fn saved_response_captured(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: Result<Option<super::super::incoming_epoch::ReadContext>, String>,
) -> impl std::future::Future<Output = Result<StationReply, SavedJsonError>> + use<> {
    saved_response_with_body(path, owner, context, ErrorBody::Include)
}

pub(in crate::telemetry_dashboard) fn saved_response_with_body(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: Result<Option<super::super::incoming_epoch::ReadContext>, String>,
    error_body: ErrorBody,
) -> impl std::future::Future<Output = Result<StationReply, SavedJsonError>> + use<> {
    let path = path.to_owned();
    async move {
        let context = context?;
        owner.check()?;
        if let Some(context) = &context {
            context.check_current()?;
        }
        let url = export_url(&owner, &path)?;
        // A local station (demo, replay file) answers here; nothing is fetched.
        let local = super::super::station_link::request("GET", &path, None);
        let local_text = local.as_ref().map(|reply| {
            let text = if error_body.read(reply.status) {
                reply.text()
            } else {
                String::new()
            };
            (reply.status, text)
        });
        #[cfg(not(target_arch = "wasm32"))]
        let (status, text) = if let Some(reply) = local_text {
            reply
        } else {
            let (connect, timeout) = super::super::native_http_timeouts(&path);
            let client = auth::build_native_http_client(owner.skip_tls(), connect, timeout)?;
            let mut request = client.get(url);
            if let Some(token) = owner.token() {
                request = request.bearer_auth(token.to_owned());
            }
            if let Some(epoch) = context
                .as_ref()
                .and_then(super::super::incoming_epoch::ReadContext::epoch)
            {
                request = request.header(
                    super::super::station_policy_context::HTTP_EPOCH_HEADER,
                    epoch,
                );
            }
            let response = read_wait(&owner, context.as_ref(), request.send())
                .await?
                .map_err(|e| {
                    SavedJsonError::transport(super::super::describe_send_failure(
                        &path, timeout, &e,
                    ))
                })?;
            let status = response.status().as_u16();
            owner.check()?;
            if (200..300).contains(&status)
                && let Some(context) = &context
            {
                context.validate_native_headers(response.headers())?;
            }
            let body = super::super::BodyRead::new(&path, timeout, response.content_length());
            let text = if error_body.read(status) {
                read_wait(&owner, context.as_ref(), response.text())
                    .await?
                    .map_err(|e| SavedJsonError {
                        message: body.failure(&e),
                        transient: (200..300).contains(&status) || temporary_http_status(status),
                    })?
            } else {
                String::new()
            };
            (status, text)
        };
        #[cfg(target_arch = "wasm32")]
        let (status, text) = if let Some(reply) = local_text {
            reply
        } else {
            let controller = web_sys::AbortController::new()
                .map_err(|_| "Export cancellation is unavailable")?;
            let _cancel = super::super::HttpAbortOnDrop(controller.clone());
            let signal = controller.signal();
            let mut request = gloo_net::http::Request::get(&url).abort_signal(Some(&signal));
            if let Some(token) = owner.token() {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            if let Some(epoch) = context
                .as_ref()
                .and_then(super::super::incoming_epoch::ReadContext::epoch)
            {
                request = request.header(
                    super::super::station_policy_context::HTTP_EPOCH_HEADER,
                    epoch,
                );
            }
            let response = read_wait(&owner, context.as_ref(), request.send())
                .await?
                .map_err(|e| SavedJsonError::transport(e.to_string()))?;
            let status = response.status();
            owner.check()?;
            if (200..300).contains(&status)
                && let Some(context) = &context
            {
                let scope = response
                    .headers()
                    .get(super::super::incoming_epoch::SCOPE_HEADER);
                let epoch = response
                    .headers()
                    .get(super::super::station_policy_context::HTTP_EPOCH_HEADER);
                context.validate_mode_headers(scope.as_deref(), epoch.as_deref())?;
            }
            let text = if error_body.read(status) {
                read_wait(&owner, context.as_ref(), response.text())
                    .await?
                    .map_err(|e| SavedJsonError {
                        message: e.to_string(),
                        transient: (200..300).contains(&status) || temporary_http_status(status),
                    })?
            } else {
                String::new()
            };
            (status, text)
        };
        owner.check()?;
        if let Some(context) = &context {
            context.check_current()?;
        }
        Ok(StationReply {
            status,
            text,
            local: local.is_some(),
        })
    }
}

/// The JS operation asks this original owner before/after its awaits. Retirement
/// also sends an abort to its exact controller; no current credential is substituted.
pub(in crate::telemetry_dashboard::recording) async fn eval_owned(
    script: &str,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    enum Message {
        Check { id: u64 },
        Complete { value: String },
        Failed { message: String },
    }
    owner.check()?;
    let mut evaluation = document::eval(script);
    loop {
        let message = match owner.wait(evaluation.recv::<Message>()).await {
            Ok(result) => result.map_err(|e| e.to_string())?,
            Err(error) => {
                let _ = evaluation.send(serde_json::json!({"abort":true}));
                return Err(error);
            }
        };
        if let Err(error) = owner.check() {
            let _ = evaluation.send(serde_json::json!({"abort":true}));
            return Err(error);
        }
        match message {
            Message::Check { id } => evaluation
                .send(serde_json::json!({"id":id,"allowed":true}))
                .map_err(|e| e.to_string())?,
            Message::Complete { value } => return Ok(value),
            Message::Failed { message } => return Err(message),
        }
    }
}

pub(in crate::telemetry_dashboard) fn use_export_lifetime()
-> std::sync::Arc<std::sync::atomic::AtomicBool> {
    let alive = use_hook(|| std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
    let retire = alive.clone();
    use_drop(move || retire.store(false, std::sync::atomic::Ordering::Release));
    alive
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(in crate::telemetry_dashboard::recording) async fn test_download_to_directory(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
    directory: &std::path::Path,
) -> Result<String, String> {
    download_csv_to_directory(path, filename, owner, directory).await
}

//! Original mounted settings view, using the existing transport/auth owners.
//! Retirement never rebinds an old draft to the new station or account.
use super::recording_download::{ExportOwner, saved_json};
use dioxus::prelude::*;
use serde::{Serialize, de::DeserializeOwned};
use std::{rc::Rc, sync::atomic::Ordering};

/// HTTP method of a settings write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verb {
    Post,
    Put,
    Patch,
    Delete,
}
impl Verb {
    /// PUT, PATCH and DELETE may answer with an empty body (read as `null`).
    fn empty_ok(self) -> bool {
        !matches!(self, Verb::Post)
    }
    fn name(self) -> &'static str {
        match self {
            Verb::Post => "POST",
            Verb::Put => "PUT",
            Verb::Patch => "PATCH",
            Verb::Delete => "DELETE",
        }
    }
}

type FailureMessage = super::recording_download::HttpFailureMessage;

fn http_failure(status: u16, body: &str) -> String {
    format!(
        "HTTP {status}: {}",
        body.chars().take(200).collect::<String>()
    )
}

/// A local station's answer, read exactly as a station response.
fn local_result<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    reply: super::station_link::Reply,
    failure_message: FailureMessage,
) -> Result<T, String> {
    write_result(verb, path, reply.status, &reply.text(), failure_message)
}

fn write_result<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    status: u16,
    text: &str,
    failure_message: FailureMessage,
) -> Result<T, String> {
    if !(200..300).contains(&status) {
        return Err(failure_message(status, text));
    }
    // Only the confirmation endpoint acknowledges a POST with no JSON.
    // Redirect pages and unrelated JSON replies cannot attest to an audit.
    let audit = verb == Verb::Post && path == super::setting_confirm::AUDIT_PATH;
    if audit && (status != 204 || !text.trim().is_empty()) {
        return Err("The station did not confirm the log entry.".into());
    }
    let text = if (audit || verb.empty_ok()) && text.trim().is_empty() {
        "null"
    } else {
        text
    };
    serde_json::from_str(text).map_err(|e| e.to_string())
}

#[derive(Clone, Copy)]
pub(in crate::telemetry_dashboard) struct Factory {
    original: Signal<Result<Rc<ExportOwner>, String>>,
}
pub(in crate::telemetry_dashboard) fn use_factory() -> Factory {
    use_factory_selected(|| true)
}
pub(in crate::telemetry_dashboard) fn use_factory_selected(
    selected: impl Fn() -> bool + 'static,
) -> Factory {
    let alive = super::recording_download::use_export_lifetime();
    let original = use_signal(move || {
        ExportOwner::capture_ordinary_selected(move || alive.load(Ordering::Acquire) && selected())
    });
    Factory { original }
}
impl Factory {
    pub(in crate::telemetry_dashboard) fn current(self) -> bool {
        self.original
            .try_peek()
            .is_ok_and(|original| original.as_ref().is_ok_and(|owner| owner.is_current()))
    }
    pub(in crate::telemetry_dashboard) fn capture(self) -> Result<Rc<ExportOwner>, String> {
        let original = self
            .original
            .try_peek()
            .map_err(|_| "Original settings view retired".to_owned())?;
        let owner = original.clone()?;
        owner.check()?;
        Ok(owner)
    }
    pub(in crate::telemetry_dashboard) fn get<T: DeserializeOwned + 'static>(
        self,
        path: &str,
    ) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
        let owner = self.capture();
        let path = path.to_owned();
        async move { bounded(saved_json(&path, owner?)).await }
    }
    /// Read a saved report using the mounted station and account's original request owner.
    pub(in crate::telemetry_dashboard) fn get_archive<T: DeserializeOwned + 'static>(
        self,
        path: &str,
    ) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
        let owner = self.capture();
        let path = path.to_owned();
        async move {
            let request = super::recording_download::saved_json_classified(
                &path,
                owner?,
                Some(super::recording_download::ReadFailureText {
                    http: archive_read_error,
                    invalid_json: Some("Cannot read the saved report data."),
                }),
            );
            bounded(async { request.await.map_err(|error| error.message) }).await
        }
    }
    pub(in crate::telemetry_dashboard) fn post<B: Serialize, T: DeserializeOwned + 'static>(
        self,
        path: &str,
        body: &B,
    ) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
        // Capture/serialize synchronously before the returned future can yield.
        let owner = self.capture();
        post_captured(path, body, owner)
    }
}
/// Original request owner captured by the caller before its first yield.
/// Reuses the same bounded transport as mounted settings without rebinding it.
pub(in crate::telemetry_dashboard) fn post_captured<B: Serialize, T: DeserializeOwned + 'static>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = path.to_owned();
    let body = serde_json::to_string(body).map_err(|e| e.to_string());
    async move { bounded(post_owned(&path, body?, owner?)).await }
}
/// Independent auth/admin/history/media requests never acquire ordinary authority.
/// The backend route classifier still decides whether an epoch is mandatory.
pub(in crate::telemetry_dashboard) fn post_captured_independent<
    B: Serialize,
    T: DeserializeOwned + 'static,
>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    post_independent_with_reason(path, body, owner, http_failure)
}
/// Keep the station's complete response available to a caller with a documented refusal format.
pub(in crate::telemetry_dashboard) fn post_independent_with_reason<
    B: Serialize,
    T: DeserializeOwned + 'static,
>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
    failure_message: FailureMessage,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = path.to_owned();
    let body = serde_json::to_vec(body).map_err(|error| error.to_string());
    async move {
        #[cfg(not(target_arch = "wasm32"))]
        let request = send_owned_class(
            Verb::Post,
            &path,
            JSON,
            body?,
            owner?,
            false,
            failure_message,
        );
        #[cfg(target_arch = "wasm32")]
        let request = send_owned_policy(
            Verb::Post,
            &path,
            JSON,
            body?,
            owner?,
            true,
            false,
            failure_message,
        );
        bounded(request).await
    }
}

/// A JSON `PUT` (station settings) with the caller's captured owner. An
/// empty success reply reads as `null`.
pub(in crate::telemetry_dashboard) fn put_captured<B: Serialize, T: DeserializeOwned + 'static>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    put_captured_with_reason(path, body, owner, http_failure)
}

/// Decode the station's complete refusal for a settings PUT whose response
/// may include a full catalog before the human-readable reason.
pub(in crate::telemetry_dashboard) fn put_captured_with_reason<
    B: Serialize,
    T: DeserializeOwned + 'static,
>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
    failure_message: FailureMessage,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = path.to_owned();
    let body = serde_json::to_vec(body).map_err(|e| e.to_string());
    async move {
        #[cfg(not(target_arch = "wasm32"))]
        let request =
            send_owned_class(Verb::Put, &path, JSON, body?, owner?, true, failure_message);
        #[cfg(target_arch = "wasm32")]
        let request = send_owned_policy(
            Verb::Put,
            &path,
            JSON,
            body?,
            owner?,
            true,
            true,
            failure_message,
        );
        bounded(request).await
    }
}
const JSON: &str = "application/json";
/// A JSON `PATCH` with the caller's captured owner.
pub(in crate::telemetry_dashboard) fn patch_captured<
    B: Serialize,
    T: DeserializeOwned + 'static,
>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = path.to_owned();
    let body = serde_json::to_string(body).map_err(|e| e.to_string());
    async move {
        bounded(send_verb(
            Verb::Patch,
            &path,
            JSON,
            body?.into_bytes(),
            owner?,
        ))
        .await
    }
}
/// A `DELETE` (no body) with the caller's captured owner.
pub(in crate::telemetry_dashboard) fn delete_captured<T: DeserializeOwned + 'static>(
    path: &str,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    let path = path.to_owned();
    async move { bounded(send_verb(Verb::Delete, &path, JSON, Vec::new(), owner?)).await }
}
/// A raw-bytes `POST` (`application/octet-stream`), e.g. an uploaded file.
pub(in crate::telemetry_dashboard) fn post_bytes_captured<T: DeserializeOwned + 'static>(
    path: &str,
    bytes: Vec<u8>,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    let path = path.to_owned();
    async move {
        bounded(send_verb(
            Verb::Post,
            &path,
            "application/octet-stream",
            bytes,
            owner?,
        ))
        .await
    }
}
/// A `DELETE` (no body) that is its own action, not a mounted settings draft:
/// the caller captures a fresh owner at the tap (`http_delete_json`), so a
/// reconnect before the tap does not retire it.
pub(in crate::telemetry_dashboard) fn delete_captured_independent<T: DeserializeOwned + 'static>(
    path: &str,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<T> {
    let path = path.to_owned();
    async move {
        bounded(send_verb_class(
            Verb::Delete,
            &path,
            JSON,
            Vec::new(),
            owner?,
            false,
        ))
        .await
    }
}
async fn send_verb<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    content_type: &'static str,
    body: Vec<u8>,
    owner: Rc<ExportOwner>,
) -> Result<T, String> {
    send_verb_class(verb, path, content_type, body, owner, true).await
}
async fn send_verb_class<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    content_type: &'static str,
    body: Vec<u8>,
    owner: Rc<ExportOwner>,
    require_ordinary: bool,
) -> Result<T, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        send_owned_class(
            verb,
            path,
            content_type,
            body,
            owner,
            require_ordinary,
            http_failure,
        )
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        send_owned_policy(
            verb,
            path,
            content_type,
            body,
            owner,
            true,
            require_ordinary,
            http_failure,
        )
        .await
    }
}
/// Critical commands reject redirects as well as retaining their gesture owner.
pub(in crate::telemetry_dashboard) fn post_captured_no_redirect<
    B: Serialize,
    T: DeserializeOwned + 'static,
>(
    path: &str,
    body: &B,
    owner: Result<Rc<ExportOwner>, String>,
) -> impl std::future::Future<Output = Result<T, String>> + 'static + use<B, T> {
    let path = path.to_owned();
    let body = serde_json::to_string(body).map_err(|e| e.to_string());
    async move {
        #[cfg(not(target_arch = "wasm32"))]
        {
            bounded(post_owned(&path, body?, owner?)).await
        }
        #[cfg(target_arch = "wasm32")]
        {
            bounded(post_owned_policy(&path, body?, owner?, true, true)).await
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
async fn post_owned<T: DeserializeOwned>(
    path: &str,
    body: String,
    owner: Rc<ExportOwner>,
) -> Result<T, String> {
    post_owned_class(path, body, owner, true).await
}
#[cfg(not(target_arch = "wasm32"))]
async fn post_owned_class<T: DeserializeOwned>(
    path: &str,
    body: String,
    owner: Rc<ExportOwner>,
    require_ordinary: bool,
) -> Result<T, String> {
    send_owned_class(
        Verb::Post,
        path,
        JSON,
        body.into_bytes(),
        owner,
        require_ordinary,
        http_failure,
    )
    .await
}
/// How long a native settings write waits for the station's answer.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const NATIVE_WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
#[cfg(not(target_arch = "wasm32"))]
async fn send_owned_class<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    content_type: &str,
    body: Vec<u8>,
    owner: Rc<ExportOwner>,
    require_ordinary: bool,
    failure_message: FailureMessage,
) -> Result<T, String> {
    if require_ordinary {
        owner.check_ordinary()?;
    } else {
        owner.check()?;
    }
    if let Some(reply) = super::station_link::request(verb.name(), path, Some(&body)) {
        return local_result(verb, path, reply, failure_message);
    }
    let base = if owner.base().is_empty() {
        "http://localhost:3000"
    } else {
        owner.base().trim_end_matches('/')
    };
    let (connect, timeout) = super::native_http_timeouts(path);
    // A write is sent once and the station saves it to disk before it
    // answers (fsync on the Pi's SD card, which stalls under recording
    // load), so it gets longer than a read's 8 s before it is given up.
    let timeout = timeout.max(NATIVE_WRITE_TIMEOUT);
    let client = crate::auth::build_native_http_client(owner.skip_tls(), connect, timeout)?;
    let method = match verb {
        Verb::Post => reqwest::Method::POST,
        Verb::Put => reqwest::Method::PUT,
        Verb::Patch => reqwest::Method::PATCH,
        Verb::Delete => reqwest::Method::DELETE,
    };
    let mut request = client
        .request(method, format!("{base}{path}"))
        .header("Content-Type", content_type)
        .body(body);
    if let Some(epoch) = owner.policy_epoch() {
        request = request.header("X-Station-Policy-Epoch", epoch);
    }
    if require_ordinary && let Some(origin) = owner.control_origin() {
        request = request.header("X-Station-Control-Origin", origin);
    }
    if let Some(token) = owner.token() {
        request = request.bearer_auth(token);
    }
    owner.check()?;
    let response = owner
        .wait(request.send())
        .await?
        .map_err(|e| super::describe_write_failure(verb.name(), path, timeout, &e))?;
    let status = response.status().as_u16();
    let text = owner
        .wait(response.text())
        .await?
        .map_err(|e| super::describe_write_failure(verb.name(), path, timeout, &e))?;
    owner.check()?;
    write_result(verb, path, status, &text, failure_message)
}
#[cfg(target_arch = "wasm32")]
async fn post_owned<T: DeserializeOwned>(
    path: &str,
    body: String,
    owner: Rc<ExportOwner>,
) -> Result<T, String> {
    post_owned_class(path, body, owner, true).await
}
#[cfg(target_arch = "wasm32")]
async fn post_owned_class<T: DeserializeOwned>(
    path: &str,
    body: String,
    owner: Rc<ExportOwner>,
    require_ordinary: bool,
) -> Result<T, String> {
    post_owned_policy(path, body, owner, true, require_ordinary).await
}
#[cfg(target_arch = "wasm32")]
async fn post_owned_policy<T: DeserializeOwned>(
    path: &str,
    body: String,
    owner: Rc<ExportOwner>,
    reject_redirects: bool,
    require_ordinary: bool,
) -> Result<T, String> {
    send_owned_policy(
        Verb::Post,
        path,
        JSON,
        body.into_bytes(),
        owner,
        reject_redirects,
        require_ordinary,
        http_failure,
    )
    .await
}
#[cfg(target_arch = "wasm32")]
async fn send_owned_policy<T: DeserializeOwned>(
    verb: Verb,
    path: &str,
    content_type: &str,
    body: Vec<u8>,
    owner: Rc<ExportOwner>,
    reject_redirects: bool,
    require_ordinary: bool,
    failure_message: FailureMessage,
) -> Result<T, String> {
    if require_ordinary {
        owner.check_ordinary()?;
    } else {
        owner.check()?;
    }
    if let Some(reply) = super::station_link::request(verb.name(), path, Some(&body)) {
        return local_result(verb, path, reply, failure_message);
    }
    let base = if owner.base().is_empty() {
        web_sys::window()
            .ok_or("Window unavailable")?
            .location()
            .origin()
            .map_err(|_| "Origin unavailable")?
    } else {
        owner.base().trim_end_matches('/').to_owned()
    };
    let controller =
        web_sys::AbortController::new().map_err(|_| "Settings cancellation unavailable")?;
    let _cancel = super::HttpAbortOnDrop(controller.clone());
    let signal = controller.signal();
    let url = format!("{base}{path}");
    let request = match verb {
        Verb::Post => gloo_net::http::Request::post(&url),
        Verb::Put => gloo_net::http::Request::put(&url),
        Verb::Patch => gloo_net::http::Request::patch(&url),
        Verb::Delete => gloo_net::http::Request::delete(&url),
    };
    let mut request = request
        .abort_signal(Some(&signal))
        .header("Content-Type", content_type);
    if reject_redirects {
        request = request.redirect(web_sys::RequestRedirect::Error);
    }
    if let Some(epoch) = owner.policy_epoch() {
        request = request.header("X-Station-Policy-Epoch", epoch);
    }
    if require_ordinary && let Some(origin) = owner.control_origin() {
        request = request.header("X-Station-Control-Origin", origin);
    }
    if let Some(token) = owner.token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let request = if verb == Verb::Delete && body.is_empty() {
        request.build().map_err(|e| e.to_string())?
    } else {
        request
            .body(js_sys::Uint8Array::from(body.as_slice()))
            .map_err(|e| e.to_string())?
    };
    owner.check()?;
    let response = owner
        .wait(request.send())
        .await?
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = owner
        .wait(response.text())
        .await?
        .map_err(|e| e.to_string())?;
    owner.check()?;
    write_result(verb, path, status, &text, failure_message)
}

pub(in crate::telemetry_dashboard) async fn bounded<T>(
    future: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        future.await
    }
    #[cfg(target_arch = "wasm32")]
    {
        let future = std::pin::pin!(future);
        match futures_util::future::select(
            future,
            Box::pin(gloo_timers::future::TimeoutFuture::new(15_000)),
        )
        .await
        {
            futures_util::future::Either::Left((result, _)) => result,
            futures_util::future::Either::Right(_) => Err("Settings request timed out".into()),
        }
    }
}

pub(in crate::telemetry_dashboard) fn archive_read_error(status: u16, body: &str) -> String {
    let body = body.trim();
    let reason = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(serde_json::Value::Object(fields)) => ["reason", "error", "message"]
            .into_iter()
            .filter_map(|key| fields.get(key)?.as_str())
            .map(str::trim)
            .find(|value| !value.is_empty())
            .map(str::to_owned),
        Ok(serde_json::Value::String(text)) => Some(text.trim().to_owned()),
        Err(_) if !body.starts_with(['<', '{', '[']) => Some(body.to_owned()),
        _ => None,
    };
    reason
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("Station request failed (HTTP {status})."))
}

#[cfg(test)]
mod archive_error_tests {
    use super::archive_read_error;

    #[test]
    fn archive_reads_show_published_reasons_and_plain_http_fallbacks() {
        for body in [
            r#"{"reason":"Index unavailable"}"#,
            r#"{"error":"Index unavailable"}"#,
            r#""Index unavailable""#,
            "  Index unavailable  ",
        ] {
            assert_eq!(archive_read_error(503, body), "Index unavailable");
        }
        for body in [
            "",
            r#"{"details":"debug-only"}"#,
            "<html>Bad gateway</html>",
            "{invalid",
        ] {
            assert_eq!(
                archive_read_error(503, body),
                "Station request failed (HTTP 503)."
            );
        }
    }
}

#[cfg(test)]
#[path = "station_settings_request_tests.rs"]
mod tests;

#[cfg(test)]
mod put_refusal_tests {
    use super::*;

    #[test]
    fn an_empty_204_acknowledges_the_confirmation_post_only() {
        let path = super::super::setting_confirm::AUDIT_PATH;
        let read = |url, status, text| {
            write_result::<serde_json::Value>(Verb::Post, url, status, text, http_failure)
        };
        assert_eq!(read(path, 204, "").unwrap(), serde_json::Value::Null);
        for (code, body) in [
            (403, ""),
            (503, ""),
            (200, "{}"),
            (200, "<html>"),
            (204, "{}"),
        ] {
            assert!(read(path, code, body).is_err());
        }
        assert!(read("/ordinary", 204, "").is_err());
        assert_eq!(read("/ordinary", 200, "{}").unwrap(), serde_json::json!({}));
        let local = super::super::station_link::Reply {
            status: 204,
            body: vec![],
            content_type: String::new(),
        };
        assert_eq!(
            local_result::<serde_json::Value>(Verb::Post, path, local, http_failure).unwrap(),
            serde_json::Value::Null
        );
    }

    #[test]
    fn typed_settings_refusals_retain_the_complete_station_reason() {
        let message = "Some settings changed since this list was opened.";
        let payload = serde_json::json!({"current": "x".repeat(360), "reason":message});
        let reply = || super::super::station_link::Reply {
            status: 409,
            body: payload.to_string().into_bytes(),
            content_type: "application/json".into(),
        };
        let original =
            local_result::<serde_json::Value>(Verb::Put, "/stationery", reply(), http_failure)
                .unwrap_err();
        assert_eq!(
            original,
            format!(
                "HTTP 409: {}",
                payload.to_string().chars().take(200).collect::<String>()
            )
        );
        let decoded =
            local_result::<serde_json::Value>(Verb::Put, "/stationery", reply(), |_, text| {
                serde_json::from_str::<serde_json::Value>(text).unwrap()["reason"]
                    .as_str()
                    .unwrap()
                    .into()
            })
            .unwrap_err();
        assert_eq!(decoded, message);
    }
}

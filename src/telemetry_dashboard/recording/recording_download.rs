#[path = "recording_export_owner.rs"]
mod export_owner;
#[path = "recording_diagnostics_view.rs"]
mod recording_diagnostics_view;
pub(in crate::telemetry_dashboard) use export_owner::{ExportOwner, STALE_OWNER_ERROR};
#[cfg(not(target_arch = "wasm32"))]
#[path = "recording_download_file.rs"]
mod local_file;

use super::layout::ThemeConfig;
#[cfg(not(target_arch = "wasm32"))]
use crate::auth;
use dioxus::prelude::*;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Recording {
    id: String,
    bytes: u64,
    active: bool,
    /// legacy, rolling, capture or attachment (older stations: absent).
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    event_type: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

impl Recording {
    fn option_label(&self) -> String {
        let size = super::recording_store_view::size_label(self.bytes);
        match self.kind.as_deref() {
            Some("capture") => format!(
                "Capture · {} · {} · {size}",
                self.event_type.as_deref().unwrap_or("event"),
                self.label.as_deref().unwrap_or(&self.id)
            ),
            Some("attachment") => format!(
                "Capture attachment · {} · {size}",
                self.label.as_deref().unwrap_or(&self.id)
            ),
            Some("rolling") => format!(
                "Rolling segment · {} · {size}{}",
                self.id
                    .trim_start_matches("rolling.")
                    .trim_end_matches(".db"),
                if self.active { " · being written" } else { "" }
            ),
            Some("legacy") => format!("Legacy · {} · {size}", self.id),
            _ => format!(
                "{} · {} bytes{}",
                self.id,
                self.bytes,
                if self.active { " · active" } else { "" }
            ),
        }
    }
}

/// Legacy files, rolling segments (`rolling.<file>.db`) and event captures
/// (`event.<type>.<folder>[.<file>].db`); never a path.
fn valid_recording_id(id: &str) -> bool {
    let Some(body) = id.strip_suffix(".db") else {
        return false;
    };
    if let Some(stamp) = body.strip_prefix("groundstation_recording_") {
        return !stamp.is_empty()
            && stamp
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-' || b == b'_');
    }
    let parts: Vec<&str> = body.split('.').collect();
    let part_ok = |p: &str| {
        !p.is_empty()
            && p.len() <= 120
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    match parts.as_slice() {
        ["rolling", file] => file.starts_with("segment_") && part_ok(file),
        ["event", kind, rest @ ..] => {
            (1..=2).contains(&rest.len()) && part_ok(kind) && rest.iter().all(|p| part_ok(p))
        }
        _ => false,
    }
}

fn download_path(id: &str) -> Result<String, String> {
    let valid = valid_recording_id(id);
    if !valid {
        return Err("Invalid recording selection. Refresh the list.".into());
    }
    Ok(format!("/api/recordings/{id}/csv"))
}

fn choose_recording(records: &[Recording], current: &str) -> String {
    if records.iter().any(|r| r.id == current) {
        current.to_owned()
    } else {
        String::new()
    }
}

#[cfg(target_arch = "wasm32")]
pub(in crate::telemetry_dashboard) async fn download_csv_path_owned(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    owner.check()?;
    let url = export_url(&owner, path)?;
    if let Some(reply) = super::station_link::request("GET", path, None) {
        if !reply.ok() {
            return Err(format!(
                "Export failed ({}): {}",
                reply.status,
                reply.text().chars().take(200).collect::<String>()
            ));
        }
        let array = js_sys::Uint8Array::from(reply.body.as_slice());
        let options = web_sys::BlobPropertyBag::new();
        options.set_type(&reply.content_type);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(
            &js_sys::Array::of1(&array),
            &options,
        )
        .map_err(|_| "Cannot create the export")?;
        save_browser_blob(&owner, &blob, filename)?;
        return Ok("Export ready. Check your downloads.".into());
    }
    let controller =
        web_sys::AbortController::new().map_err(|_| "Export cancellation is unavailable")?;
    let _cancel = super::HttpAbortOnDrop(controller.clone());
    let signal = controller.signal();
    let mut request = gloo_net::http::Request::get(&url).abort_signal(Some(&signal));
    if let Some(token) = owner.token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = owner
        .wait(request.send())
        .await?
        .map_err(|e| e.to_string())?;
    if !response.ok() {
        let status = response.status();
        let body = owner.wait(response.text()).await?.unwrap_or_default();
        return Err(format!(
            "Export failed ({status}): {}",
            body.chars().take(200).collect::<String>()
        ));
    }
    let response: web_sys::Response = response.into();
    owner.check()?;
    let promise = response.blob().map_err(|_| "Export body is unavailable")?;
    let value = owner
        .wait(wasm_bindgen_futures::JsFuture::from(promise))
        .await?
        .map_err(|_| "Export body could not be read")?;
    let blob: web_sys::Blob = value.dyn_into().map_err(|_| "Invalid export body")?;
    save_browser_blob(&owner, &blob, filename)?;
    Ok("Export ready. Check your downloads.".into())
}

#[cfg(target_arch = "wasm32")]
fn save_browser_blob(
    owner: &ExportOwner,
    blob: &web_sys::Blob,
    filename: &str,
) -> Result<(), String> {
    use wasm_bindgen::JsCast;
    struct ObjectUrl(Option<String>);
    impl Drop for ObjectUrl {
        fn drop(&mut self) {
            if let Some(url) = self.0.take() {
                let _ = web_sys::Url::revoke_object_url(&url);
            }
        }
    }
    owner.check()?;
    let address = web_sys::Url::create_object_url_with_blob(blob)
        .map_err(|_| "Cannot create export download")?;
    let mut object = ObjectUrl(Some(address.clone()));
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("Document is unavailable")?;
    let link: web_sys::HtmlAnchorElement = document
        .create_element("a")
        .map_err(|_| "Cannot create download")?
        .dyn_into()
        .map_err(|_| "Invalid download element")?;
    link.set_href(&address);
    link.set_download(filename);
    let body = document.body().ok_or("Document body is unavailable")?;
    owner.check()?;
    body.append_child(&link)
        .map_err(|_| "Cannot attach download")?;
    link.click();
    link.remove();
    let address = object.0.take().ok_or("Export download was retired")?;
    gloo_timers::callback::Timeout::new(60_000, move || {
        let _ = web_sys::Url::revoke_object_url(&address);
    })
    .forget();
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) async fn download_csv_path_owned(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    owner.check()?;
    let directory = dirs::download_dir()
        .or_else(dirs::document_dir)
        .ok_or("No Downloads or Documents directory is available")?;
    download_csv_to_directory(path, filename, owner, &directory).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_csv_to_directory(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
    directory: &std::path::Path,
) -> Result<String, String> {
    owner.check()?;
    if let Some(reply) = super::station_link::request("GET", path, None) {
        if !reply.ok() {
            return Err(format!(
                "Export failed ({}): {}",
                reply.status,
                reply.text().chars().take(200).collect::<String>()
            ));
        }
        let mut output =
            local_file::Output::create(directory, filename).map_err(|e| e.to_string())?;
        output.write(&reply.body).map_err(|e| e.to_string())?;
        let target = output
            .finish(|| owner.check().map_err(std::io::Error::other))
            .map_err(|e| {
                format!("Cannot publish export without replacing an existing file: {e}")
            })?;
        return Ok(format!("Saved export to {}", target.display()));
    }
    let base = if owner.base().is_empty() {
        "http://localhost:3000"
    } else {
        owner.base().trim_end_matches('/')
    };
    let client = auth::build_native_http_client(
        owner.skip_tls(),
        std::time::Duration::from_secs(10),
        std::time::Duration::from_secs(600),
    )?;
    let mut request = client.get(format!("{base}{path}"));
    if let Some(token) = owner.token() {
        request = request.bearer_auth(token.to_owned());
    }
    let mut response = owner
        .wait(request.send())
        .await?
        .map_err(|e| e.to_string())?;
    owner.check()?;
    if !response.status().is_success() {
        let status = response.status();
        let body = owner.wait(response.text()).await?.unwrap_or_default();
        owner.check()?;
        return Err(format!(
            "Export failed ({status}): {}",
            body.chars().take(200).collect::<String>()
        ));
    }
    owner.check()?;
    let mut output = local_file::Output::create(directory, filename).map_err(|e| e.to_string())?;
    while let Some(chunk) = owner
        .wait(response.chunk())
        .await?
        .map_err(|e| e.to_string())?
    {
        owner.check()?;
        output.write(&chunk).map_err(|e| e.to_string())?;
    }
    owner.check()?;
    let target = output
        .finish(|| owner.check().map_err(std::io::Error::other))
        .map_err(|e| format!("Cannot publish export without replacing an existing file: {e}"))?;
    owner.check()?;
    Ok(format!("Saved export to {}", target.display()))
}

/// A station GET read into memory (a replay bundle to open in the offline
/// workspace), with the caller's captured owner. At most `max_bytes`.
pub(in crate::telemetry_dashboard) async fn saved_bytes(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    owner.check()?;
    let url = export_url(&owner, path)?;
    // A local station (demo, replay file) answers here; nothing is fetched.
    if let Some(reply) = super::station_link::request("GET", path, None) {
        if !reply.ok() {
            return Err(format!(
                "HTTP {}: {}",
                reply.status,
                reply.text().chars().take(200).collect::<String>()
            ));
        }
        if reply.body.len() > max_bytes {
            return Err(format!("The download exceeds {} MiB.", max_bytes >> 20));
        }
        return Ok(reply.body);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let client = auth::build_native_http_client(
            owner.skip_tls(),
            std::time::Duration::from_secs(10),
            std::time::Duration::from_secs(120),
        )?;
        let mut request = client.get(url);
        if let Some(token) = owner.token() {
            request = request.bearer_auth(token.to_owned());
        }
        let mut response = owner
            .wait(request.send())
            .await?
            .map_err(|e| e.to_string())?;
        owner.check()?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = owner.wait(response.text()).await?.unwrap_or_default();
            return Err(format!(
                "HTTP {status}: {}",
                body.chars().take(200).collect::<String>()
            ));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = owner
            .wait(response.chunk())
            .await?
            .map_err(|e| e.to_string())?
        {
            owner.check()?;
            bytes.extend_from_slice(&chunk);
            if bytes.len() > max_bytes {
                return Err(format!("The download exceeds {} MiB.", max_bytes >> 20));
            }
        }
        Ok(bytes)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let controller =
            web_sys::AbortController::new().map_err(|_| "Download cancellation is unavailable")?;
        let _cancel = super::HttpAbortOnDrop(controller.clone());
        let signal = controller.signal();
        let mut request = gloo_net::http::Request::get(&url).abort_signal(Some(&signal));
        if let Some(token) = owner.token() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        let response = owner
            .wait(request.send())
            .await?
            .map_err(|e| e.to_string())?;
        owner.check()?;
        if !response.ok() {
            let status = response.status();
            let body = owner.wait(response.text()).await?.unwrap_or_default();
            return Err(format!(
                "HTTP {status}: {}",
                body.chars().take(200).collect::<String>()
            ));
        }
        let bytes = owner
            .wait(response.binary())
            .await?
            .map_err(|e| e.to_string())?;
        owner.check()?;
        if bytes.len() > max_bytes {
            return Err(format!("The download exceeds {} MiB.", max_bytes >> 20));
        }
        Ok(bytes)
    }
}

fn export_url(owner: &ExportOwner, path: &str) -> Result<String, String> {
    owner.check()?;
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\r')
        || path.contains('\n')
    {
        return Err("Invalid station export path".into());
    }
    if owner.base().is_empty() {
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(format!("http://localhost:3000{path}"));
        #[cfg(target_arch = "wasm32")]
        return Ok(path.to_owned());
    }
    Ok(format!("{}{path}", owner.base().trim_end_matches('/')))
}

/// Only transport and temporary server failures permit retaining an ORIGINAL
/// server lease. Owner retirement, authorization and invalid JSON fail closed.
fn temporary_http_status(status: u16) -> bool {
    matches!(status, 408 | 429 | 500 | 502 | 503 | 504)
}
pub(in crate::telemetry_dashboard) struct SavedJsonError {
    pub message: String,
    pub transient: bool,
}
impl SavedJsonError {
    fn transport(message: String) -> Self {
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
    let request = saved_json_classified(path, owner);
    async move { request.await.map_err(|error| error.message) }
}
pub(super) fn saved_json_classified<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    // Capture synchronously, before the async function's first poll.
    let context = super::incoming_epoch::context_for_path(path, owner.has_ordinary_policy());
    saved_json_captured(path, owner, context)
}
pub(in crate::telemetry_dashboard) fn saved_json_classified_in_context<
    T: serde::de::DeserializeOwned,
>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: super::incoming_epoch::ReadContext,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    saved_json_captured(path, owner, Ok(Some(context)))
}
pub(in crate::telemetry_dashboard) fn saved_json_in_context<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: super::incoming_epoch::ReadContext,
) -> impl std::future::Future<Output = Result<T, String>> + use<T> {
    let request = saved_json_captured(path, owner, Ok(Some(context)));
    async move { request.await.map_err(|error| error.message) }
}
async fn read_wait<F: std::future::Future>(
    owner: &ExportOwner,
    context: Option<&super::incoming_epoch::ReadContext>,
    future: F,
) -> Result<F::Output, String> {
    match context {
        Some(context) => context.wait(owner, future).await,
        None => owner.wait(future).await,
    }
}
fn saved_json_captured<T: serde::de::DeserializeOwned>(
    path: &str,
    owner: std::rc::Rc<ExportOwner>,
    context: Result<Option<super::incoming_epoch::ReadContext>, String>,
) -> impl std::future::Future<Output = Result<T, SavedJsonError>> + use<T> {
    let path = path.to_owned();
    async move {
        let context = context?;
        owner.check()?;
        if let Some(context) = &context {
            context.check_current()?;
        }
        let url = export_url(&owner, &path)?;
        // A local station (demo, replay file) answers here; nothing is fetched.
        let local = super::station_link::request("GET", &path, None);
        #[cfg(not(target_arch = "wasm32"))]
        let (status, text) = if let Some(reply) = &local {
            (reply.status, reply.text())
        } else {
            let (connect, timeout) = super::native_http_timeouts(&path);
            let client = auth::build_native_http_client(owner.skip_tls(), connect, timeout)?;
            let mut request = client.get(url);
            if let Some(token) = owner.token() {
                request = request.bearer_auth(token.to_owned());
            }
            if let Some(epoch) = context
                .as_ref()
                .and_then(super::incoming_epoch::ReadContext::epoch)
            {
                request = request.header(super::station_policy_context::HTTP_EPOCH_HEADER, epoch);
            }
            let response = read_wait(&owner, context.as_ref(), request.send())
                .await?
                .map_err(|e| SavedJsonError::transport(e.to_string()))?;
            let status = response.status().as_u16();
            owner.check()?;
            if (200..300).contains(&status)
                && let Some(context) = &context
            {
                context.validate_native_headers(response.headers())?;
            }
            let text = read_wait(&owner, context.as_ref(), response.text())
                .await?
                .map_err(|e| SavedJsonError {
                    message: e.to_string(),
                    transient: (200..300).contains(&status) || temporary_http_status(status),
                })?;
            (status, text)
        };
        #[cfg(target_arch = "wasm32")]
        let (status, text) = if let Some(reply) = &local {
            (reply.status, reply.text())
        } else {
            let controller = web_sys::AbortController::new()
                .map_err(|_| "Export cancellation is unavailable")?;
            let _cancel = super::HttpAbortOnDrop(controller.clone());
            let signal = controller.signal();
            let mut request = gloo_net::http::Request::get(&url).abort_signal(Some(&signal));
            if let Some(token) = owner.token() {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            if let Some(epoch) = context
                .as_ref()
                .and_then(super::incoming_epoch::ReadContext::epoch)
            {
                request = request.header(super::station_policy_context::HTTP_EPOCH_HEADER, epoch);
            }
            let response = read_wait(&owner, context.as_ref(), request.send())
                .await?
                .map_err(|e| SavedJsonError::transport(e.to_string()))?;
            let status = response.status();
            owner.check()?;
            if (200..300).contains(&status)
                && let Some(context) = &context
            {
                let scope = response.headers().get(super::incoming_epoch::SCOPE_HEADER);
                let epoch = response
                    .headers()
                    .get(super::station_policy_context::HTTP_EPOCH_HEADER);
                context.validate_mode_headers(scope.as_deref(), epoch.as_deref())?;
            }
            let text = read_wait(&owner, context.as_ref(), response.text())
                .await?
                .map_err(|e| SavedJsonError {
                    message: e.to_string(),
                    transient: (200..300).contains(&status) || temporary_http_status(status),
                })?;
            (status, text)
        };
        owner.check()?;
        if let Some(context) = &context {
            context.check_current()?;
        }
        if !(200..300).contains(&status) && local.is_some() {
            // A local station (demo, replay) says in words why it has no answer.
            return Err(SavedJsonError {
                message: text.chars().take(300).collect(),
                transient: false,
            });
        }
        if !(200..300).contains(&status) {
            // A stale export response must never clear a newer account's session.
            return Err(SavedJsonError {
                message: format!(
                    "Export request failed ({status}): {}",
                    text.chars().take(200).collect::<String>()
                ),
                transient: temporary_http_status(status),
            });
        }
        serde_json::from_str(&text).map_err(|e| SavedJsonError::from(e.to_string()))
    }
}

/// The JS operation asks this original owner before/after its awaits. Retirement
/// also sends an abort to its exact controller; no current credential is substituted.
pub(super) async fn eval_owned(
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
pub(super) async fn test_download_to_directory(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
    directory: &std::path::Path,
) -> Result<String, String> {
    download_csv_to_directory(path, filename, owner, directory).await
}

pub(in crate::telemetry_dashboard) fn input_utc_ms(value: &str) -> Result<i64, String> {
    let format = time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]");
    let date = time::PrimitiveDateTime::parse(value, format)
        .map_err(|_| "Choose a valid UTC date and time.".to_string())?;
    i64::try_from(date.assume_utc().unix_timestamp_nanos() / 1_000_000).map_err(|e| e.to_string())
}
fn range_path(start: &str, end: &str) -> Result<String, String> {
    let start = input_utc_ms(start)?;
    let end = input_utc_ms(end)?;
    if start < 0 || end <= start {
        return Err("End time must be later than start time.".into());
    }
    Ok(format!("/api/recordings/csv?start_ms={start}&end_ms={end}"))
}
#[derive(Clone, Deserialize)]
struct ClockStatus {
    utc_ms: u64,
    network_utc_ms: Option<i64>,
    can_set_system_time: bool,
    #[serde(default)]
    set_system_time_permission: bool,
    #[serde(default)]
    system_time_unavailable_reason: Option<String>,
    /// SEDSnet 6 time base; missing from older backends.
    #[serde(default)]
    network_time_base: Option<NetworkTimeBase>,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct NetworkTimeBase {
    epoch: u16,
    newest_seen_epoch: u16,
    holding: bool,
    steps_allowed: bool,
    steps: u32,
    last_step: Option<NetworkTimeStep>,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct NetworkTimeStep {
    delta_ms: i64,
    reason: String,
    age_ms: u64,
}
fn span_text(ms: u64) -> String {
    match ms {
        0..10_000 => format!("{ms} ms"),
        10_000..120_000 => format!("{} s", ms / 1000),
        120_000..7_200_000 => format!("{} min", ms / 60_000),
        _ => format!("{:.1} h", ms as f64 / 3_600_000.0),
    }
}
/// Status lines for the network time base: epoch, step policy, last step.
fn time_base_lines(base: &NetworkTimeBase) -> Vec<String> {
    let mut epoch = format!("Time base: epoch {}", base.epoch);
    if base.newest_seen_epoch > base.epoch {
        epoch += &format!(" (re-anchoring to epoch {})", base.newest_seen_epoch);
    }
    if base.holding {
        epoch += ", holding until its source adopts this epoch";
    }
    let policy = if base.steps_allowed {
        "Steps allowed: corrections over 1 s step at once; smaller ones slew at 20 ppm."
    } else {
        "Steps inhibited (Armed through Recovery): every correction slews at 20 ppm."
    };
    let mut lines = vec![epoch, policy.to_string()];
    lines.push(match &base.last_step {
        Some(step) => format!(
            "Last step: {}{} ({}), {} ago; {} steps since start",
            if step.delta_ms < 0 { "-" } else { "+" },
            span_text(step.delta_ms.unsigned_abs()),
            step.reason.replace('_', " "),
            span_text(step.age_ms),
            base.steps
        ),
        None => "No network clock step since start".to_string(),
    });
    lines
}
fn utc_label(ms: i128) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(ms * 1_000_000)
        .map(|d| format!("{d} (UTC)"))
        .unwrap_or_else(|_| "Unknown".into())
}
fn client_now_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }
}
#[component]
fn RangeAndClock() -> Element {
    let mut start = use_signal(String::new);
    let mut end = use_signal(String::new);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    rsx! {
        fieldset {
            legend { "Export a time range from all local recordings" }
            label { "Start (UTC, inclusive) " input { r#type:"datetime-local", value:"{start}", oninput: move |e| start.set(e.value()) } }
            label { "End (UTC, exclusive) " input { r#type:"datetime-local", value:"{end}", oninput: move |e| end.set(e.value()) } }
            button { disabled:busy(), onclick:move |_| {
                match range_path(&start(), &end()) {
                    Err(e) => message.set(e),
                    Ok(path) => { let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}}; busy.set(true); spawn(async move {
                        let result=download_csv_path_owned(&path, "telemetry-range.csv",owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));} busy.set(false);
                    }); }
                }
            }, "Download date-range CSV" }
            p { "Automatically searches saved database contents. Old data recorded with a wrong clock remains under its original timestamp; use a session download below if needed." }
        }
        p { role: "status", "{message}" }
    }
}

#[component]
pub fn SystemClockSettings() -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut clock = use_signal(|| None::<ClockStatus>);
    let mut refresh = use_signal(|| 0u32);
    let mut confirmed = use_signal(|| false);
    let mut manual = use_signal(String::new);
    use_effect(move || {
        let _ = refresh();
        spawn(async move {
            match settings_owner.get::<ClockStatus>("/api/system/time").await {
                Ok(c) => clock.set(Some(c)),
                Err(_) if !settings_owner.current() => (),
                Err(e) => message.set(format!("Could not read station clock: {e}")),
            }
        });
    });
    let can_set = clock.read().as_ref().is_some_and(|c| c.can_set_system_time);
    let has_network = clock
        .read()
        .as_ref()
        .is_some_and(|c| c.network_utc_ms.is_some());
    let mut sync = move |body: serde_json::Value| {
        busy.set(true);
        spawn(async move {
            match settings_owner
                .post::<_, ClockStatus>("/api/system/time", &body)
                .await
            {
                Ok(c) => {
                    clock.set(Some(c));
                    confirmed.set(false);
                    message.set("OS clock updated immediately. Network UTC source accepted; network time steps to it if over 1 s off while steps are allowed, otherwise slews.".into());
                }
                Err(_) if !settings_owner.current() => return,
                Err(e) => message.set(format!("Clock update failed: {e}")),
            }
            busy.set(false);
        });
    };
    rsx! {
           section { class: "system-clock-settings",
               h3 { "Station system date/time" }
               if let Some(c) = clock.read().as_ref() {
                   p { "OS: {utc_label(c.utc_ms as i128)}" }
                   if let Some(network) = c.network_utc_ms { p { "Network: {utc_label(network as i128)}" } }
                   if let Some(base) = &c.network_time_base {
                       for line in time_base_lines(base) { p { "{line}" } }
                   }
               }
               button { disabled:busy(), onclick:move |_| refresh += 1, "Refresh time and permission" }
               if can_set {
                   p { "OS updates immediately. Network time steps to a correction over 1 s while steps are allowed (Startup/Idle); otherwise it slews." }
                   details {
                       summary { "About clock synchronization" }
                       p { "A network correction over 1 s steps the network clock at once and starts a new time-base epoch while steps are allowed (Startup/Idle); smaller corrections, and every correction from Armed through Recovery, slew at 20 ppm. Monotonic timers are preserved. NTP settings remain unchanged. A large OS clock change may require signing in again." }
                   }
                   label { input { r#type:"checkbox", checked:confirmed(), onchange:move |e| confirmed.set(e.checked()) } "Change this station’s system clock" }
                   button { disabled:busy() || !confirmed(), onclick:move |_| sync(serde_json::json!({"source":"client","utc_ms":client_now_ms()})), "Set OS + network from this device" }
                   button { disabled:busy() || !confirmed() || !has_network, onclick:move |_| sync(serde_json::json!({"source":"network"})), "Set OS from current network UTC" }
                   label { "Set date/time (UTC) " input { r#type:"datetime-local", value:"{manual}", oninput:move |e| manual.set(e.value()) } }
                   button { disabled:busy() || !confirmed(), onclick:move |_| {
                       match input_utc_ms(&manual()) { Ok(ms)=>sync(serde_json::json!({"source":"client","utc_ms":ms})), Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e) }
                   }, "Set selected date/time" }
               } else if let Some(c) = clock.read().as_ref() {
                   if !c.set_system_time_permission { p { "Set System Date/Time permission is required." } }
                   else if let Some(reason) = &c.system_time_unavailable_reason { p { "{reason}" } }
                   else { p { "OS clock updates are unavailable on this host." } }
               }
           }
           p { role:"status", "{message}" }
       }
}

#[component]
pub fn RecordingDownloads(theme: ThemeConfig) -> Element {
    let mut recordings = use_signal(Vec::<Recording>::new);
    let mut selected = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut loading = use_signal(|| false);
    let mut downloading = use_signal(|| false);
    let mut refresh = use_signal(|| 0u32);
    let mut selection_epoch = use_signal(|| 1u64);
    let mut list_owner = use_signal(|| None::<std::rc::Rc<ExportOwner>>);
    let mut query_epoch = use_signal(|| 1u64);
    // The recording open in the saved-data replay (never live data).
    let mut replaying = use_signal(|| None::<String>);
    let mut reviewing = use_signal(|| None::<String>);
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(200).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let retired = list_owner
                .peek()
                .as_ref()
                .is_some_and(|owner| !owner.is_current());
            if retired {
                list_owner.set(None);
                query_epoch.set(query_epoch.with_peek(|epoch| epoch.saturating_add(1)));
                loading.set(false);
                downloading.set(false);
                selection_epoch.set(selection_epoch().saturating_add(1));
                selected.set(String::new());
                recordings.set(Vec::new());
                status.set("Station or login changed. Refresh recordings before exporting.".into());
            }
        }
    });
    use_effect(move || {
        let _ = refresh();
        let expected_query = (*query_epoch.peek()).saturating_add(1);
        query_epoch.set(expected_query);
        let owner = match ExportOwner::capture_selected(move || {
            expected_query != u64::MAX
                && query_epoch
                    .try_peek()
                    .is_ok_and(|epoch| *epoch == expected_query)
        }) {
            Ok(owner) => owner,
            Err(error) => {
                status.set(error);
                return;
            }
        };
        list_owner.set(Some(owner.clone()));
        loading.set(true);
        spawn(async move {
            let result = saved_json::<Vec<Recording>>("/api/recordings", owner.clone()).await;
            if !owner.is_current() {
                return;
            }
            match result {
                Ok(next) => {
                    let choice = choose_recording(&next, &selected.read());
                    if choice != selected() {
                        downloading.set(false);
                        selection_epoch.set(selection_epoch().saturating_add(1));
                    }
                    selected.set(choice);
                    recordings.set(next);
                    status.set(String::new());
                }
                Err(error) => status.set(format!("Could not load recordings: {error}")),
            }
            loading.set(false);
        });
    });
    rsx! {
        section { style:"border:1px solid {theme.border};border-radius:10px;padding:10px;color:{theme.text_primary};background:{theme.panel_background};",
            h2 { "Data Export" }
            p { style:"margin:0 0 8px;color:{theme.text_muted};font-size:13px;", "Pick a recording, then the data to export." }
            super::recording_store_view::RecordingStorePanel { theme: theme.clone(), on_select: move |id: String| {
                if id != selected() { downloading.set(false); selection_epoch.set(selection_epoch().saturating_add(1)); selected.set(id); }
                refresh += 1;
            }, on_replay: move |id: String| replaying.set(Some(id)), on_review: move |id: String| reviewing.set(Some(id)) }
            if let Some(id) = replaying() {
                super::saved_replay::SavedReplayView { key: "{id}", recording: id.clone(), theme: theme.clone(), on_close: move |_| replaying.set(None) }
            }
            if let Some(id) = reviewing() {
                super::flight_review_view::RecordingReviewPanel { key: "{id}", theme: theme.clone(), recording: id.clone(), on_close: move |_| reviewing.set(None) }
            }
            super::burn_report_view::BurnReportsPanel { theme: theme.clone() }
            details { class:"gs-info", summary {"What's included"}
                div {
                    p { "Available in Test Fire, HITL, Integrated ground test and normal mode. The station records all the time into a rolling store; launches, aborts and every station sequence are also saved as protected event captures. Pick any of them below." }
                    p { class:"gs26-igt-export-note", "Integrated ground test recordings: the full CSV ends with a data_provenance column. simulated marks replayed flight data (SIM_SAMPLE rows, and FC flight states while the FC replayed); real marks board data; ground_station marks station rows. Other recordings keep the usual columns." }
                    p { "Full recording CSV includes every saved row with source identity, receive/source timestamps, values and payload bytes. Select channels and a formatter below to focus the export. A rolling segment that is still being written exports the rows committed so far; event captures are complete once listed." }
                }
            }
            div { style:"display:flex;gap:8px;flex-wrap:wrap;",
                select { aria_label:"Recording to download", value:"{selected}", disabled:loading() || downloading(),
                    onchange:move |e| {
                        let next = e.value();
                        if next != selected() { downloading.set(false); selection_epoch.set(selection_epoch().saturating_add(1)); selected.set(next); }
                    },
                    option { value:"", "1. Select a recording…" }
                    if recordings.read().is_empty() { option { value:"", "No recordings yet" } }
                    for recording in recordings.read().iter() {
                        option { value:"{recording.id}", "{recording.option_label()}" }
                    }
                }
                button { disabled:loading() || downloading(), onclick:move |_| refresh += 1,
                    if loading() { "Refreshing…" } else { "Refresh recordings" }
                }
                button { disabled:selected.read().is_empty() || downloading(), onclick:move |_| {
                    let id = selected();
                    let original_id = id.clone();
                    let original_epoch = selection_epoch();
                    let owner = match ExportOwner::capture_selected(move || {
                        original_epoch != u64::MAX
                            && selection_epoch.try_peek().is_ok_and(|epoch| *epoch == original_epoch)
                            && selected.try_peek().is_ok_and(|current| *current == original_id)
                    }) { Ok(owner) => owner, Err(error) => { status.set(error); return; } };
                    downloading.set(true);
                    status.set("Downloading CSV…".into());
                    spawn(async move {
                        let path = download_path(&id);
                        let result = match path { Ok(path) => download_csv_path_owned(&path, &format!("{}.csv", id.trim_end_matches(".db")), owner.clone()).await, Err(error) => Err(error) };
                        if owner.is_current() { status.set(result.unwrap_or_else(|error| format!("Download failed: {error}"))); downloading.set(false); }
                    });
                }, if downloading() { "Downloading…" } else { "Download full recording CSV" } }
                button { disabled: selected.read().is_empty(), onclick: move |_| replaying.set(Some(selected())), "Replay selected recording" }
            }
            RecoveryHistoryExport {}
            ChecklistExport {}
            if !selected.read().is_empty() {
                div {key:"recording-tools-{selected}-{selection_epoch}",
                    super::sd_recording_import::SDRecordingImport {recording:selected(),onimport:move |id:String| {if id != selected() {downloading.set(false);selection_epoch.set(selection_epoch().saturating_add(1));selected.set(id);}refresh+=1;}}
                    super::report_studio::ReportStudio {recording:selected()}
                    recording_diagnostics_view::RecordedDiagnostics {recording:selected()}
                }
            } else { p { "Select a recording first, then choose the data to export." } }
            details { summary { "Legacy CSV / clock settings" } RangeAndClock {} }
            p { role:"status", style:"overflow-wrap:anywhere;", "{status}" }
        }
    }
}

#[component]
fn ChecklistExport() -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    rsx! { section {
        h3 { "Checklists" }
        div {style:"display:flex;gap:8px;flex-wrap:wrap;",
            for (path, file, label) in [("/api/checklists/export", "checklists.json", "Export checklists"), ("/api/checklists/export.csv", "checklist-signoffs.csv", "Export sign-offs CSV")] {
                button {disabled:busy(),onclick:move |_| {
                    let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}};
                    busy.set(true);
                    spawn(async move {
                        let result=download_csv_path_owned(path,file,owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));}
                        busy.set(false);
                    });
                }, "{label}"}
            }
        }
        if !message.read().is_empty() {p {role:"status", "{message}"}}
    }}
}

/// Recovery history belongs with recording exports, never in the global header.
#[component]
fn RecoveryHistoryExport() -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    rsx! { section { class:"gs26-recovery-export",
        h3 { "Recovery history" }
        div { style:"display:flex;gap:8px;flex-wrap:wrap;",
            for kind in ["json", "csv"] {
                button { disabled:busy(), onclick:move |_| {
                    let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}};
                    busy.set(true);
                    spawn(async move {
                        let result=download_csv_path_owned(&format!("/api/recovery/export.{kind}"), &format!("launch-recovery-history.{kind}"),owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));}
                        busy.set(false);
                    });
                }, "Export recovery {kind}" }
            }
        }
        if !message.read().is_empty() { p {role:"status", "{message}"} }
    }}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_transport_and_temporary_http_failures_allow_original_lease_retention() {
        for status in [408, 429, 500, 502, 503, 504] {
            assert!(temporary_http_status(status));
        }
        for status in [200, 400, 401, 403, 404, 409, 422] {
            assert!(!temporary_http_status(status));
        }
        assert!(!SavedJsonError::from("Invalid JSON fixture").transient);
        assert!(!SavedJsonError::from("Owner retired fixture".to_owned()).transient);
        assert!(SavedJsonError::transport("Synthetic disconnect".into()).transient);
    }
    #[test]
    fn export_tab_has_a_distinct_persistent_id() {
        use super::super::{_main_tab_from_str, _main_tab_to_str, MainTab};
        assert_eq!(_main_tab_to_str(MainTab::DataExport), "data-export");
        assert!(_main_tab_from_str("data-export") == MainTab::DataExport);
        assert!(_main_tab_from_str("data") == MainTab::Data);
    }
    #[test]
    fn date_range_is_explicit_utc_and_validated() {
        assert_eq!(input_utc_ms("2026-01-01T00:00").unwrap(), 1767225600000);
        assert!(
            range_path("2026-01-01T00:00", "2026-01-01T00:01")
                .unwrap()
                .contains("start_ms=1767225600000")
        );
        assert!(range_path("2026-01-01T00:01", "2026-01-01T00:00").is_err());
        assert!(input_utc_ms("2026-02-30T00:00").is_err());
    }
    #[test]
    fn csv_route_and_selection_are_mode_independent() {
        let id = "groundstation_recording_2026-09-16_12-00-00_000.db";
        assert_eq!(
            download_path(id).unwrap(),
            format!("/api/recordings/{id}/csv")
        );
        assert!(download_path("../auth.db").is_err());
        let records = vec![Recording {
            id: id.into(),
            bytes: 1,
            active: true,
            kind: None,
            event_type: None,
            label: None,
        }];
        for id in [
            "rolling.segment_2026-11-20_12-00-00_000.db",
            "event.fill.2026-11-20_12-00-00_000_fill.db",
            "event.launch.f1.groundstation_recording_1.db",
        ] {
            assert_eq!(
                download_path(id).unwrap(),
                format!("/api/recordings/{id}/csv")
            );
        }
        for bad in [
            "event.fill..db",
            "event.fill.a/b.db",
            "rolling.other.db",
            "event.fill.a.b.c.db",
            "x.db",
        ] {
            assert!(download_path(bad).is_err(), "{bad}");
        }
        assert_eq!(choose_recording(&records, ""), "");
        assert_eq!(choose_recording(&records, id), id);
        assert!(choose_recording(&[], id).is_empty());
    }
    #[test]
    fn clock_capability_distinguishes_host_limits_from_account_permission() {
        let clock: ClockStatus = serde_json::from_value(serde_json::json!({
            "utc_ms":1_800_000_000_000u64,"network_utc_ms":1_799_999_000_000i64,
            "can_set_system_time":false,"set_system_time_permission":true,
            "system_time_unavailable_reason":"Linux host needs CAP_SYS_TIME"
        }))
        .unwrap();
        assert!(clock.set_system_time_permission);
        assert!(!clock.can_set_system_time);
        assert!(
            clock
                .system_time_unavailable_reason
                .unwrap()
                .contains("CAP_SYS_TIME")
        );
        assert_eq!(clock.network_time_base, None);
    }
    #[test]
    fn clock_status_decodes_and_describes_the_network_time_base() {
        let clock: ClockStatus = serde_json::from_value(serde_json::json!({
            "utc_ms":1_800_000_000_000u64,"network_utc_ms":1_800_000_000_000i64,
            "can_set_system_time":true,"set_system_time_permission":true,
            "system_time_unavailable_reason":null,
            "network_time_base":{"epoch":3,"newest_seen_epoch":4,"holding":true,
                "steps_allowed":false,"steps":2,
                "last_step":{"delta_ms":-13_680_000i64,"reason":"utc_anchor",
                    "from_epoch":2,"to_epoch":3,"age_ms":150_000u64}}
        }))
        .unwrap();
        let lines = time_base_lines(clock.network_time_base.as_ref().unwrap());
        assert_eq!(
            lines[0],
            "Time base: epoch 3 (re-anchoring to epoch 4), holding until its source adopts this epoch"
        );
        assert!(lines[1].starts_with("Steps inhibited"));
        assert_eq!(
            lines[2],
            "Last step: -3.8 h (utc anchor), 2 min ago; 2 steps since start"
        );
        let idle: NetworkTimeBase = serde_json::from_value(serde_json::json!({
            "epoch":0,"newest_seen_epoch":0,"holding":false,"steps_allowed":true,
            "steps":0,"last_step":null
        }))
        .unwrap();
        let lines = time_base_lines(&idle);
        assert_eq!(lines[0], "Time base: epoch 0");
        assert!(lines[1].starts_with("Steps allowed: corrections over 1 s step at once"));
        assert_eq!(lines[2], "No network clock step since start");
        let unconfigured: ClockStatus = serde_json::from_value(serde_json::json!({
            "utc_ms":1u64,"network_utc_ms":null,"can_set_system_time":false,
            "network_time_base":null
        }))
        .unwrap();
        assert_eq!(unconfigured.network_time_base, None);
    }
}

/// Save a complete portable replay, without a subsequent backend request.
pub(in crate::telemetry_dashboard) async fn save_replay_file(
    value: &serde_json::Value,
    standalone: bool,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    owner.check()?;
    let contents = if standalone {
        portable_replay_html(value)?
    } else {
        serde_json::to_string(value).map_err(|e| e.to_string())?
    };
    let extension = if standalone { "html" } else { "json" };
    if contents.len() > 64 * 1024 * 1024 {
        return Err("Replay exceeds 64 MiB. Select a smaller recording.".into());
    }
    owner.check()?;
    #[cfg(target_arch = "wasm32")]
    {
        let sequence = js_sys::Array::new();
        sequence.push(&wasm_bindgen::JsValue::from_str(&contents));
        let blob = web_sys::Blob::new_with_str_sequence(&sequence)
            .map_err(|_| "Cannot create replay file")?;
        save_browser_blob(&owner, &blob, &format!("recording.seds-replay.{extension}"))?;
        Ok("Replay exported. Import this file without a station connection.".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let directory = dirs::download_dir()
            .or_else(dirs::document_dir)
            .ok_or("No Downloads or Documents directory")?;
        let mut output =
            local_file::Output::create(&directory, &format!("recording.seds-replay.{extension}"))
                .map_err(|e| e.to_string())?;
        output
            .write(contents.as_bytes())
            .map_err(|e| e.to_string())?;
        owner.check()?;
        let path = output
            .finish(|| owner.check().map_err(std::io::Error::other))
            .map_err(|e| e.to_string())?;
        owner.check()?;
        Ok(format!("Replay saved to {}", path.display()))
    }
}

/// Puts the station's terrain around the recorded track into a standalone
/// replay (`replay_terrain`): the heightmap, then imagery tiles up to the cap.
/// Returns what it added, in words for the export status. A station without
/// terrain there, or an unreachable terrain route, leaves the file as it was.
pub(in crate::telemetry_dashboard) async fn embed_standalone_terrain(
    file: &mut serde_json::Value,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    use super::replay_terrain::{
        STANDALONE_TERRAIN_MAX_BYTES, TILE_MAX_BYTES, embed, heightmap_path,
    };
    let Some(path) = heightmap_path(file) else {
        return Ok("No terrain: the recording has no GPS fix.".into());
    };
    let heightmap = saved_json::<serde_json::Value>(&path, owner.clone())
        .await
        .unwrap_or(serde_json::Value::Null);
    owner.check()?;
    let embedded = embed(file, heightmap, STANDALONE_TERRAIN_MAX_BYTES, |tile| {
        let owner = owner.clone();
        async move { saved_bytes(&tile, owner, TILE_MAX_BYTES).await.ok() }
    })
    .await;
    owner.check()?;
    Ok(embedded.note())
}

/// The standalone file carries its player, data and config. It runs from file://
/// without a web server, login, external models, scripts or network requests.
pub(in crate::telemetry_dashboard) fn offline_replay_script() -> Result<String, String> {
    // Every module is shipped with the app/export. Imported recording files
    // cannot select executable URLs or replace these assets.
    let assets = serde_json::json!({
        "core":include_str!("../../../station_ui/rendering/three/three.core.js"),
        "three":include_str!("../../../station_ui/rendering/three/three.module.js"),
        "scene":include_str!("../../../station_ui/rendering/three/replay-scene.js"),
        "software":include_str!("../../../station_ui/rendering/three/software-renderer.js"),
        "terrain":include_str!("../../../station_ui/rendering/three/terrain.js"),
        "license":include_str!("../../../station_ui/rendering/three/LICENSE")
    });
    let assets = serde_json::to_string(&assets)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let viewer = include_str!("../../../station_ui/rendering/three/offline-replay.js");
    Ok(format!(
        r#"if(!globalThis.GSLoadReplay3D){{
const assets={assets};let loading;const urls=[];
const moduleURL=text=>{{const url=URL.createObjectURL(new Blob([text],{{type:'text/javascript'}}));urls.push(url);return url;}};
globalThis.GSReplay3DLicense=assets.license;
globalThis.GSLoadReplay3D=()=>loading||=(async()=>{{
 const core=moduleURL(assets.core);
 const three=moduleURL(assets.three.replaceAll("'./three.core.js'",JSON.stringify(core)));
 const scene=moduleURL(assets.scene);
 const software=moduleURL(assets.software.replaceAll("'./three.module.js'",JSON.stringify(three)));
 const terrain=moduleURL(assets.terrain.replaceAll("'./replay-scene.js'",JSON.stringify(scene)));
 const [T,visuals,fallback]=await Promise.all([import(three),import(scene),import(software)]);
 return {{T,...visuals,SoftwareRenderer:fallback.SoftwareRenderer,loadTerrain:()=>import(terrain)}};
}})();
addEventListener('pagehide',()=>{{for(const url of urls)URL.revokeObjectURL(url);}},{{once:true}});
}}
{viewer}"#
    ))
}

fn portable_replay_html(value: &serde_json::Value) -> Result<String, String> {
    let data = serde_json::to_string(value)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let viewer = offline_replay_script()?;
    let diagnostic_viewer = include_str!("recording_diagnostics.js");
    Ok(format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Saved vehicle replay</title><style>body{{font:16px system-ui;background:#101827;color:#f1f5f9;margin:20px;max-width:1100px}}button,select,input{{font:inherit;min-height:44px;margin:4px}}button,select{{background:#1e293b;color:white;border:1px solid #64748b;border-radius:6px;padding:6px 12px}}label{{display:block}}#import{{box-sizing:border-box;max-width:calc(100% - 8px)}}svg text{{font-family:system-ui}}</style><h1>Saved vehicle replay</h1><label>Import another portable JSON replay <input id="import" type="file" accept=".json"></label><p id="status" role="status"></p><main id="replay"></main><section id="diagnostics"></section><script type="application/json" id="recording">{data}</script><script>{viewer}
{diagnostic_viewer}
let player,diagnosticViewer;function load(text){{const next=GSOfflineReplay.validate(text);GSRecordedDiagnostics.validate(next);player?.dispose();diagnosticViewer?.dispose();player=GSOfflineReplay.mount(document.getElementById('replay'),next);diagnosticViewer=GSRecordedDiagnostics.mount(document.getElementById('diagnostics'),next);document.getElementById('status').textContent='Offline file · no backend connection';}}load(document.getElementById('recording').textContent);document.getElementById('import').onchange=async e=>{{try{{const file=e.target.files[0];if(!file)return;if(file.size>GSOfflineReplay.MAX_BYTES)throw Error('Replay exceeds 64 MiB.');load(await file.text());}}catch(error){{document.getElementById('status').textContent='Import failed: '+error.message;}}}};</script></html>"#
    ))
}

#[cfg(test)]
#[test]
fn portable_html_embeds_config_and_escapes_script_end_from_saved_labels() {
    let value = serde_json::json!({"format":"seds-replay","schema":{"unit":"psi"},"valve_mappings":[{"label":"</script><script>bad()"}]});
    let html = portable_replay_html(&value).unwrap();
    assert!(!html.contains("</script><script>bad()"));
    assert!(html.contains("\\u003c/script>"));
    assert!(html.contains("Offline file · no backend connection"));
    assert!(html.contains("const MAX_BYTES"));
}

#[cfg(test)]
#[test]
fn offline_three_assets_and_license_are_embedded_without_recording_supplied_code() {
    let script = offline_replay_script().unwrap();
    let encoded = script
        .split("const assets=")
        .nth(1)
        .unwrap()
        .split(";let loading;")
        .next()
        .unwrap();
    let assets: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert!(
        assets["license"]
            .as_str()
            .unwrap()
            .contains("Permission is hereby granted")
    );
    assert!(assets["core"].as_str().unwrap().contains("class Vector3"));
    assert!(
        assets["scene"]
            .as_str()
            .unwrap()
            .contains("ReplayMotorStand")
    );
    assert!(script.contains("URL.createObjectURL(new Blob"));
    assert!(!script.contains("</script>"));
    let html =
        portable_replay_html(&serde_json::json!({"label":"</script>\u{2028}\u{2029}"})).unwrap();
    assert!(!html.contains("</script>\u{2028}"));
    assert!(!html.contains('\u{2028}'));
    assert!(!html.contains('\u{2029}'));
    assert!(html.contains("\\u003c/script>\\u2028\\u2029"));
}

#[cfg(test)]
#[test]
fn actual_offline_html_export_contains_roundtrip_configuration_and_saved_samples() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/offline-flight.json")).unwrap();
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored, data);
    if let Some(path) = std::env::var_os("GS_REPLAY_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

#[cfg(test)]
#[test]
fn actual_inverted_valve_export_keeps_saved_labels_and_raw_values() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/offline-valve-semantics.json"
    ))
    .unwrap();
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored, data);
    assert_eq!(restored["valve_mappings"][0]["true_label"], "Closed");
    assert_eq!(restored["valve_mappings"][2]["true_label"], "On");
    assert_eq!(restored["samples"][0]["values"][6], 2);
    if let Some(path) = std::env::var_os("GS_REPLAY_INVERTED_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

/// The standalone HTML of a flight with the station's terrain embedded
/// (`replay_terrain::embed`): the fixture heightmap and a 256 px imagery tile
/// for every tile the scene paints. `GS_REPLAY_TERRAIN_HTML_PROOF` saves it for
/// `tests/standalone-terrain-browser.mjs`.
#[cfg(test)]
#[test]
fn standalone_html_export_carries_terrain_and_imagery() {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/backend-contract/replay-export/flight.json"
    ))
    .unwrap();
    for (field, empty) in [
        ("schema", serde_json::json!({})),
        (
            "view_config",
            serde_json::json!({"stages": [], "ground_systems": []}),
        ),
        ("layout", serde_json::json!({})),
        ("valve_mappings", serde_json::json!([])),
    ] {
        if data[field].is_null() {
            data[field] = empty;
        }
    }
    let heightmap: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/backend-contract/terrain/heightmap.json"
    ))
    .unwrap();
    let path = super::replay_terrain::heightmap_path(&data).unwrap();
    assert!(
        path.starts_with("/api/terrain/heightmap?lat=31.757998&lon=-102.046028&extent_m="),
        "{path}"
    );
    // A green-brown 256 px PNG with a grid line, as a stand-in for station imagery.
    let mut tile = Vec::new();
    image::RgbImage::from_fn(256, 256, |x, y| {
        if x == 0 || y == 0 {
            image::Rgb([60, 60, 40])
        } else {
            image::Rgb([150, 140, 90])
        }
    })
    .write_to(
        &mut std::io::Cursor::new(&mut tile),
        image::ImageFormat::Png,
    )
    .unwrap();
    let embedded = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(super::replay_terrain::embed(
            &mut data,
            heightmap.clone(),
            super::replay_terrain::STANDALONE_TERRAIN_MAX_BYTES,
            |_| std::future::ready(Some(tile.clone())),
        ));
    assert!(
        embedded.heightmap
            && embedded.tiles == super::replay_terrain::imagery_tiles(&heightmap).len()
    );
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored["replay_extras"]["terrain"], heightmap);
    assert_eq!(
        restored["replay_extras"]["terrain_tiles"]
            .as_object()
            .unwrap()
            .len(),
        embedded.tiles
    );
    // The scene's terrain module travels in the file too.
    assert!(html.contains("loadTerrain:()=>import(terrain)") && html.contains("decodeHeightmap"));
    assert!(
        html.len() < data.to_string().len() + 2 * 1024 * 1024 + 400_000,
        "terrain stays within its cap"
    );
    if let Some(path) = std::env::var_os("GS_REPLAY_TERRAIN_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

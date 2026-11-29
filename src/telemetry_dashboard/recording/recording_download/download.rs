//! Recording list, CSV downloads and saved-byte transfers.
use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct Recording {
    pub(super) id: String,
    pub(super) bytes: u64,
    pub(super) active: bool,
    /// legacy, rolling, capture or attachment (older stations: absent).
    #[serde(default)]
    pub(super) kind: Option<String>,
    #[serde(default)]
    pub(super) event_type: Option<String>,
    #[serde(default)]
    pub(super) label: Option<String>,
}

impl Recording {
    pub(super) fn option_label(&self) -> String {
        let size = super::super::recording_store_view::size_label(self.bytes);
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
pub(super) fn valid_recording_id(id: &str) -> bool {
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

pub(super) fn download_path(id: &str) -> Result<String, String> {
    let valid = valid_recording_id(id);
    if !valid {
        return Err("Invalid recording selection. Refresh the list.".into());
    }
    Ok(format!("/api/recordings/{id}/csv"))
}

pub(super) fn choose_recording(records: &[Recording], current: &str) -> String {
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
    if let Some(reply) = super::super::station_link::request("GET", path, None) {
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
    let _cancel = super::super::HttpAbortOnDrop(controller.clone());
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
pub(super) fn save_browser_blob(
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
pub(super) async fn download_csv_to_directory(
    path: &str,
    filename: &str,
    owner: std::rc::Rc<ExportOwner>,
    directory: &std::path::Path,
) -> Result<String, String> {
    owner.check()?;
    if let Some(reply) = super::super::station_link::request("GET", path, None) {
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
    if let Some(reply) = super::super::station_link::request("GET", path, None) {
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
        let _cancel = super::super::HttpAbortOnDrop(controller.clone());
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

pub(super) fn export_url(owner: &ExportOwner, path: &str) -> Result<String, String> {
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
pub(super) fn temporary_http_status(status: u16) -> bool {
    matches!(status, 408 | 429 | 500 | 502 | 503 | 504)
}

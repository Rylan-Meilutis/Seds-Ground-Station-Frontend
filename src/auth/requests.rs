//! Authentication requests use the credential captured for this operation.
use super::*;

pub(super) struct RequestError {
    pub(super) unauthorized: bool,
    pub(super) message: String,
}

impl RequestError {
    pub(super) fn unreadable(status: u16) -> Self {
        // Headers have already established whether this session was rejected.
        Self::http(
            status,
            format!("HTTP {status}. Could not read the station reply."),
        )
    }

    pub(super) fn http(status: u16, message: String) -> Self {
        Self {
            unauthorized: status == 401,
            message,
        }
    }
}

impl From<String> for RequestError {
    fn from(message: String) -> Self {
        Self {
            unauthorized: false,
            message,
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn auth_request(
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    _skip_tls_verify: bool,
) -> Result<String, RequestError> {
    if let Some(result) = local_auth(method, url, body) {
        return result;
    }
    use gloo_net::http::Request;
    let mut request = if method == "GET" {
        Request::get(url)
    } else {
        Request::post(url)
    };
    if let Some(token) = token {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = if let Some(body) = body {
        request
            .header("Content-Type", "application/json")
            .body(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
    } else {
        request.send().await
    }
    .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|_| RequestError::unreadable(status))?;
    if !(200..300).contains(&status) {
        return Err(RequestError::http(status, format_http_error(status, &text)));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn auth_request(
    method: &str,
    url: &str,
    body: Option<&str>,
    token: Option<&str>,
    skip_tls_verify: bool,
) -> Result<String, RequestError> {
    if let Some(result) = local_auth(method, url, body) {
        return result;
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = if method == "GET" {
        client.get(url)
    } else {
        client.post(url)
    };
    if let Some(body) = body {
        request = request
            .header("Content-Type", "application/json")
            .body(body.to_string());
    }
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|_| RequestError::unreadable(status.as_u16()))?;
    if !status.is_success() {
        return Err(RequestError::http(
            status.as_u16(),
            format_http_error(status, &text),
        ));
    }
    Ok(text)
}

pub(super) fn build_url(base: &str, path: &str) -> Result<String, String> {
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let base = base.trim().trim_end_matches('/').to_string();
    if !base.is_empty() {
        return Ok(format!("{base}{path}"));
    }

    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window().ok_or("no window".to_string())?;
        let origin = window
            .location()
            .origin()
            .map_err(|_| "failed to read window origin".to_string())?;
        Ok(format!("{origin}{path}"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(format!("http://localhost:3000{path}"))
    }
}

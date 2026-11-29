//! Authenticated GET/POST requests.
use super::*;

#[cfg(target_arch = "wasm32")]
pub(super) async fn auth_request_get(
    url: &str,
    _skip_tls_verify: bool,
    include_token: bool,
    clear_on_unauthorized: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("GET", url, None) {
        return result;
    }
    use gloo_net::http::Request;

    let mut request = Request::get(url);
    if include_token && let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if clear_on_unauthorized && status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn auth_request_get(
    url: &str,
    skip_tls_verify: bool,
    include_token: bool,
    clear_on_unauthorized: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("GET", url, None) {
        return result;
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client.get(url.to_string());
    if include_token && let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if clear_on_unauthorized && status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn auth_request_post_json(
    url: &str,
    body: &str,
    _skip_tls_verify: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("POST", url, Some(body)) {
        return result;
    }
    use gloo_net::http::Request;

    let mut request = Request::post(url).header("Content-Type", "application/json");
    if let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request
        .body(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn auth_request_post_json(
    url: &str,
    body: &str,
    skip_tls_verify: bool,
) -> Result<String, String> {
    if let Some(result) = local_auth("POST", url, Some(body)) {
        return result;
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client
        .post(url.to_string())
        .header("Content-Type", "application/json")
        .body(body.to_string());
    if let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(text)
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn auth_request_post_empty(
    url: &str,
    _skip_tls_verify: bool,
) -> Result<(), String> {
    if let Some(result) = local_auth("POST", url, None) {
        return result.map(|_| ());
    }
    use gloo_net::http::Request;

    let mut request = Request::post(url);
    if let Some(token) = current_token() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if status == 401 {
        clear_current_session();
    }
    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &text));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn auth_request_post_empty(
    url: &str,
    skip_tls_verify: bool,
) -> Result<(), String> {
    if let Some(result) = local_auth("POST", url, None) {
        return result.map(|_| ());
    }
    let client = build_native_auth_client(skip_tls_verify)?;
    let mut request = client.post(url.to_string());
    if let Some(token) = current_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format_native_auth_error(&e.to_string(), skip_tls_verify))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_current_session();
    }
    if !status.is_success() {
        return Err(format_http_error(status, &text));
    }
    Ok(())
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

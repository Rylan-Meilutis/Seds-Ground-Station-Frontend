//! User-facing status for the Simulator page's two existing, read-only documents.
use super::*;
use dioxus::prelude::*;
use serde_json::Value;

pub(in crate::telemetry_dashboard) async fn read_object(
    path: &str,
    name: &str,
) -> Result<Value, String> {
    let owner = recording_download::ExportOwner::capture_observer_selected(|| true)
        .map_err(|_| "The station connection changed.".to_owned())?;
    let context = incoming_epoch::context_for_path(path, false);
    let request = recording_download::saved_response_captured(path, owner, context);
    #[cfg(target_arch = "wasm32")]
    let read = match futures_util::future::select(
        Box::pin(request),
        Box::pin(gloo_timers::future::TimeoutFuture::new(15_000)),
    )
    .await
    {
        futures_util::future::Either::Left((reply, _)) => reply,
        futures_util::future::Either::Right(_) => return Err("The station did not respond.".into()),
    };
    #[cfg(not(target_arch = "wasm32"))]
    let read = request.await;
    let reply = read.map_err(|_| "Could not reach the station.".to_owned())?;
    document(reply.status, &reply.text, name)
}

fn document(status: u16, body: &str, name: &str) -> Result<Value, String> {
    let body = body.trim();
    let value = serde_json::from_str::<Value>(body).ok();
    if (200..300).contains(&status) {
        return value
            .filter(Value::is_object)
            .ok_or_else(|| format!("The station returned an unreadable {name}."));
    }
    if status == 404 {
        return Err(format!("This station does not provide the {name}."));
    }
    let reason = match value.as_ref() {
        Some(Value::String(text)) => Some(text.as_str()),
        Some(fields) => ["reason", "message", "error"]
            .iter()
            .find_map(|key| fields.get(*key)?.as_str()),
        None => Some(body),
    };
    match reason
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('<'))
    {
        Some(text) => Err(text.to_owned()),
        None if status == 401 || status == 403 => {
            Err(format!("Station access refused (HTTP {status})."))
        }
        None => Err(format!("Station unavailable (HTTP {status}).")),
    }
}

pub(super) async fn read_saved_list(path: &str) -> Result<Value, String> {
    let value = read_object(path, "saved run list").await?;
    saved_list(value)
}

fn saved_list(value: Value) -> Result<Value, String> {
    if value.get("runs").is_some_and(Value::is_array) {
        Ok(value)
    } else {
        Err("The station returned an unreadable saved run list.".into())
    }
}

#[component]
pub(super) fn ReadNotice(reason: String) -> Element {
    if reason.chars().count() > 72 {
        rsx! {
            div { class: "gs-btn-row", p {class:"gs-disabled-reason",role:"status","Station response available."}
                info_modal::InfoButton {title:"Station response",body:reason,full_size:true}
            }
        }
    } else {
        rsx! {p {class:"gs-disabled-reason",role:"status","{reason}"}}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_archive_requires_an_explicit_list() {
        for response in [serde_json::json!({}), serde_json::json!({"runs": null})] {
            assert!(saved_list(response).is_err());
        }
        let empty = serde_json::json!({"runs": []});
        assert_eq!(saved_list(empty.clone()), Ok(empty));
        let with_rows =
            serde_json::json!({"runs":[{"id":"west","name":"Desk"},{"id":"east","name":"Desk"}]});
        assert_eq!(saved_list(with_rows.clone()), Ok(with_rows));
    }

    #[test]
    fn neutral_responses_preserve_station_text_without_exposing_proxy_markup() {
        assert_eq!(
            document(403, r#"{"reason":"Reader access required."}"#, "catalog").unwrap_err(),
            "Reader access required."
        );
        assert_eq!(
            document(503, "<html>invented proxy</html>", "catalog").unwrap_err(),
            "Station unavailable (HTTP 503)."
        );
        assert_eq!(
            document(404, "", "catalog").unwrap_err(),
            "This station does not provide the catalog."
        );
        assert_eq!(
            document(200, "[]", "catalog").unwrap_err(),
            "The station returned an unreadable catalog."
        );
        assert_eq!(
            document(200, r#"{"name":"Archive"}"#, "catalog").unwrap()["name"],
            "Archive"
        );
    }
}

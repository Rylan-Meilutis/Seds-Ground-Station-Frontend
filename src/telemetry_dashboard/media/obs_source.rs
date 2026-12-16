use super::neutral_request_owner::{self, Factory};
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::json;

const PATH: &str = "/api/studio/obs-key";

#[derive(Clone, Deserialize)]
struct KeyStatus {
    #[serde(deserialize_with = "read_key_id")]
    key_id: Option<String>,
    program_url: Option<String>,
}

fn read_key_id<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Option<String>, D::Error> {
    let id = Option::<String>::deserialize(source)?;
    if id.as_ref().is_some_and(|id| {
        id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    }) {
        return Err(serde::de::Error::custom("Invalid OBS source ID"));
    }
    Ok(id)
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Create,
    Replace,
    Revoke,
}

impl Change {
    fn label(self) -> &'static str {
        match self {
            Self::Create => "Create address",
            Self::Replace => "Replace address",
            Self::Revoke => "Revoke address",
        }
    }

    fn confirmation(self) -> &'static str {
        match self {
            Self::Create => "Anyone with the address can watch.",
            Self::Replace => "The old address will stop working.",
            Self::Revoke => "This address will stop working.",
        }
    }
}

pub(super) fn supplied_station_reason(error: &str) -> Option<String> {
    let start = error.find('{')?;
    let value: serde_json::Value = serde_json::from_str(&error[start..]).ok()?;
    value.get("reason")?.as_str().map(str::to_owned)
}

fn station_reason(error: &str) -> String {
    if let Some(reason) = supplied_station_reason(error) {
        return reason;
    }
    if error.contains("404") {
        "This station does not offer OBS addresses.".into()
    } else {
        "The station could not confirm the source status.".into()
    }
}

async fn read_status(
    authority: Factory,
    mut current: Signal<Option<KeyStatus>>,
    mut busy: Signal<bool>,
    mut error: Signal<String>,
) {
    busy.set(true);
    error.set(String::new());
    match authority.get::<KeyStatus>(PATH).await {
        Ok(mut updated) => {
            // A status reply contains no secret. Keep a just-issued address only
            // if the station still reports that same key at this mount.
            if let Some(previous) = current.peek().as_ref()
                && previous.key_id == updated.key_id
            {
                updated.program_url = previous.program_url.clone();
            }
            current.set(Some(updated));
        }
        Err(reason) => {
            current.set(None);
            error.set(station_reason(&reason));
        }
    }
    busy.set(false);
}

async fn copy_address(address: String) -> bool {
    let bridge = document::eval(
        r#"
        const address = await dioxus.recv();
        try { await navigator.clipboard.writeText(address); return true; } catch {}
        const field = document.createElement('textarea');
        field.value = address;
        document.body.appendChild(field);
        try { field.select(); return document.execCommand('copy'); }
        catch { return false; }
        finally { field.remove(); }
    "#,
    );
    bridge.send(address).is_ok() && bridge.join::<bool>().await.unwrap_or(false)
}

#[component]
pub(super) fn ObsSource() -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut current = use_signal(|| None::<KeyStatus>);
    let mut busy = use_signal(|| true);
    let mut error = use_signal(String::new);
    let mut notice = use_signal(String::new);
    let mut confirm = use_signal(|| None::<Change>);
    use_future(move || authority.run(read_status(authority, current, busy, error)));
    if !authority.current() {
        return neutral_request_owner::retired_notice();
    }
    let snapshot = current();
    let active = snapshot.as_ref().and_then(|status| status.key_id.clone());
    let issued = snapshot
        .and_then(|status| status.program_url)
        .filter(|relative| relative.starts_with("/api/media-assets/program?"))
        .map(|relative| {
            format!(
                "{}{relative}",
                super::UrlConfig::base_http().trim_end_matches('/')
            )
        });
    let mut apply = move |change: Change| {
        if busy() || !authority.current() {
            return;
        }
        let id = current.peek().as_ref().and_then(|key| key.key_id.clone());
        let body = match (change, id.as_deref()) {
            (Change::Create, None) => json!({}),
            (Change::Replace | Change::Revoke, Some(id)) => json!({"replace_key_id":id}),
            _ => return,
        };
        busy.set(true);
        confirm.set(None);
        error.set(String::new());
        notice.set(String::new());
        authority.spawn(async move {
            let response = if let (Change::Revoke, Some(id)) = (change, id) {
                crate::telemetry_dashboard::http_delete_json::<KeyStatus>(&format!("{PATH}/{id}"))
                    .await
            } else {
                authority.post::<_, KeyStatus>(PATH, &body).await
            };
            match response {
                Ok(status) => {
                    current.set(Some(status));
                    notice.set(
                        match change {
                            Change::Create => "Address created.",
                            Change::Replace => "Address replaced.",
                            Change::Revoke => "Address revoked.",
                        }
                        .into(),
                    );
                }
                Err(reason) => {
                    current.set(None);
                    error.set(station_reason(&reason));
                }
            }
            busy.set(false);
        });
    };

    rsx! {
        section { class: "gs-card gs-fit", "data-obs-source": "", aria_label: "OBS source address",
            if busy() {
                p { class: "gs-disabled-reason", role: "status",
                    if current().is_none() { "Loading source status…" } else { "Waiting for the station…" }
                }
            } else if !error().is_empty() {
                p { class: "gs-disabled-reason", role: "status", "{error}" }
                div { class: "gs-btn-row",
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_| {
                        if authority.current() { notice.set(String::new()); authority.spawn(read_status(authority,current,busy,error)); }
                    }, "Refresh status" }
                }
            } else if let Some(change) = confirm() {
                div { class:"gs-card", role:"alertdialog", aria_label:change.label(),
                    h4 { "{change.label()}?" }
                    p { "{change.confirmation()}" }
                    if change != Change::Create { p { "The programme will keep running." } }
                    div { class:"gs-btn-row",
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", autofocus:true,
                            onmounted:move |event| async move { let _ = event.data().set_focus(true).await; },
                            onclick:move |_| confirm.set(None), "Cancel" }
                        button { r#type:"button", class:if change == Change::Create {"gs-btn gs-btn--primary"} else {"gs-btn gs-btn--danger"},
                            onclick:move |_| apply(change), "{change.label()}" }
                    }
                }
            } else {
                if active.is_some() {
                    p { role:"status", "Source address active." }
                    div { class:"gs-btn-row",
                        if let Some(url) = issued {
                            button { r#type:"button", class:"gs-btn gs-btn--primary", onclick:move |_| {
                                let url = url.clone();
                                authority.spawn(async move {
                                    notice.set(if copy_address(url).await {"Address copied."} else {"Could not copy the address."}.into());
                                });
                            }, "Copy address" }
                        } else {
                            button { r#type:"button", class:"gs-btn gs-btn--primary", disabled:true, "Copy address" }
                        }
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_| confirm.set(Some(Change::Replace)), "Replace address" }
                        button { r#type:"button", class:"gs-btn gs-btn--danger", onclick:move |_| confirm.set(Some(Change::Revoke)), "Revoke address" }
                    }
                    if current().is_some_and(|status| status.program_url.is_none()) {
                        p { class:"gs-disabled-reason", "Replace the address to copy it again." }
                    }
                } else {
                    p { class:"gs-empty", role:"status", "No address yet." }
                    div { class:"gs-btn-row", button { r#type:"button", class:"gs-btn gs-btn--primary",
                        onclick:move |_| confirm.set(Some(Change::Create)), "Create address" } }
                }
                if !notice().is_empty() { p { role:"status", "{notice}" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_status_is_safe_to_use_as_a_single_path_segment() {
        let key = |id: &str| serde_json::from_value::<KeyStatus>(json!({"key_id":id}));
        assert!(key("example_1-A").is_ok());
        for invalid in ["", "..", "/other", "other?argument", "%2f"] {
            assert!(key(invalid).is_err());
        }
        let missing: KeyStatus = serde_json::from_value(json!({"key_id":null})).unwrap();
        assert!(missing.key_id.is_none() && missing.program_url.is_none());
    }

    #[test]
    fn station_refusal_text_is_shown_without_http_or_internal_codes() {
        let error = r#"HTTP 409: {"code":"obs_key_changed","reason":"The address changed."}"#;
        assert_eq!(station_reason(error), "The address changed.");
        assert_eq!(
            station_reason("HTTP 404"),
            "This station does not offer OBS addresses."
        );
        assert_eq!(
            station_reason("connection closed"),
            "The station could not confirm the source status."
        );
    }
}

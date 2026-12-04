//! Settings › Ground Station › Pairing › Pair extra hardware (GroundStation26
//! docs/integration/device-pairing.md).
//!
//! The station shows a one-time code; the device (the HTFP UI first) enters
//! it and receives its own board data upload token. Everything specific to a
//! kind of hardware (its name, what its credential may do, where the code is
//! typed) comes from the station's kind list, so a new kind needs no UI
//! change. Below the code: the devices pairing gave a token (the station's
//! upload-token list, filtered), and the manual token issue as a fallback.
use super::form_controls::{MAX_BUTTON_CHOICES, SelectOption, SettingSelect, choice_chip_style};
use super::layout::ThemeConfig;
use super::neutral_request_owner;
use super::recording::board_sd_upload::{
    TOKENS_PATH, UploadToken, UploadTokenAdmin, UploadTokenList,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

pub(crate) const KINDS_PATH: &str = "/api/pairing/device-kinds";
pub(crate) const CODES_PATH: &str = "/api/pairing/device-codes";
/// Token lifetime the panel offers by default (days).
const DEFAULT_TTL_DAYS: u32 = 365;

/// One kind of extra hardware the station pairs with.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct DeviceKind {
    pub kind: String,
    pub label: String,
    pub permissions: Vec<String>,
    pub description: String,
    /// Shown beside the code.
    pub instructions: String,
}

/// `POST /api/pairing/device-codes`: the code, shown once.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct CreatedCode {
    pub id: String,
    pub code: String,
    pub kind: String,
    pub label: Option<String>,
    pub expires_at_ms: i64,
    pub expires_in_ms: i64,
    pub ttl_hours: u64,
    pub instructions: String,
}

/// `GET /api/pairing/device-codes/{id}`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct CodeStatus {
    pub id: String,
    pub kind: String,
    pub label: Option<String>,
    /// `waiting`, `claimed`, `expired` or `cancelled`.
    pub state: String,
    pub expires_at_ms: i64,
    pub expires_in_ms: i64,
    pub device_name: Option<String>,
    pub claimed_at_ms: Option<i64>,
    pub token_id: Option<String>,
    pub reason: Option<String>,
}

#[derive(Serialize)]
struct CreateRequest {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    ttl_hours: u32,
}

/// The code on screen: what the station said and when, by this device's clock,
/// it stops being valid (the station's remaining time, so a skewed clock does
/// not matter).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    created: CreatedCode,
    status: CodeStatus,
    deadline_ms: i64,
}

/// `m:ss` left.
fn countdown(left_ms: i64) -> String {
    let seconds = (left_ms.max(0) + 999) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The line under the code for a status.
fn state_line(status: &CodeStatus, kind_label: &str) -> String {
    match status.state.as_str() {
        "waiting" => format!("Waiting for the {kind_label} to enter the code…"),
        "claimed" => format!(
            "Paired: {}",
            status.device_name.as_deref().unwrap_or("the device")
        ),
        "expired" => "The code expired before a device entered it. Show a new code.".into(),
        "cancelled" => status
            .reason
            .clone()
            .unwrap_or_else(|| "The code was cancelled.".into()),
        other => format!("Code state: {other}"),
    }
}

/// Tokens pairing issued, newest first.
fn paired_tokens(tokens: &[UploadToken]) -> Vec<UploadToken> {
    let mut paired: Vec<_> = tokens
        .iter()
        .filter(|t| t.paired.is_some())
        .cloned()
        .collect();
    paired.sort_by_key(|t| std::cmp::Reverse(t.created_ms));
    paired
}

fn ttl_hours(days: &str) -> Result<u32, String> {
    match days.trim().parse::<u32>() {
        Ok(days @ 1..=365) => Ok(days * 24),
        _ => Err("Valid days must be a whole number from 1 to 365.".into()),
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn DevicePairingAdmin(theme: ThemeConfig) -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut kinds = use_signal(|| None::<Vec<DeviceKind>>);
    let mut chosen = use_signal(String::new);
    let mut label = use_signal(String::new);
    let mut days = use_signal(|| DEFAULT_TTL_DAYS.to_string());
    let mut shown = use_signal(|| None::<Shown>);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut tokens = use_signal(Vec::<UploadToken>::new);
    let mut refresh = use_signal(|| 0u32);
    let mut tick = use_signal(|| 0u64);
    use_future(move || {
        authority.run(async move {
            match authority.get::<Vec<DeviceKind>>(KINDS_PATH).await {
                Ok(list) => {
                    if let Some(first) = list.first() {
                        chosen.set(first.kind.clone());
                    }
                    kinds.set(Some(list));
                }
                Err(error) => {
                    kinds.set(Some(Vec::new()));
                    message.set(format!("Could not read the hardware kinds: {error}"));
                }
            }
        })
    });
    use_effect(move || {
        let _ = refresh();
        authority.spawn(async move {
            match authority.get::<Vec<UploadToken>>(TOKENS_PATH).await {
                Ok(list) => tokens.set(list),
                Err(error) => message.set(format!("Could not list paired devices: {error}")),
            }
        });
    });
    // While a code waits: its state once a second (and the countdown).
    use_future(move || {
        authority.run(async move {
            loop {
                super::sequence_progress_host::delay(1_000).await;
                let waiting = shown
                    .peek()
                    .as_ref()
                    .filter(|s| s.status.state == "waiting")
                    .map(|s| s.created.id.clone());
                let Some(id) = waiting else { continue };
                tick += 1;
                match authority
                    .get::<CodeStatus>(&format!("{CODES_PATH}/{id}"))
                    .await
                {
                    Ok(status) => {
                        let claimed = status.state == "claimed";
                        let now = crate::telemetry_dashboard::current_wallclock_ms();
                        let mut current = shown.write();
                        if let Some(s) = current.as_mut().filter(|s| s.created.id == status.id) {
                            s.deadline_ms = now + status.expires_in_ms;
                            s.status = status;
                        }
                        drop(current);
                        if claimed {
                            refresh += 1;
                        }
                    }
                    Err(error) => message.set(format!("Could not read the code's state: {error}")),
                }
            }
        })
    });
    let Some(kind_list) = kinds.read().clone() else {
        return rsx! { section {class:"station-positions-admin","aria-label":"Pair extra hardware","data-device-pairing":"", h3 {"Pair extra hardware"} p {"Loading…"}} };
    };
    let selected = kind_list.iter().find(|k| k.kind == *chosen.read()).cloned();
    let kind_label = |kind: &str| {
        kind_list
            .iter()
            .find(|k| k.kind == kind)
            .map_or_else(|| kind.to_owned(), |k| k.label.clone())
    };
    let show_code = move |_| {
        let kind = chosen.peek().clone();
        let hours = match ttl_hours(&days.peek()) {
            Ok(hours) => hours,
            Err(error) => {
                message.set(error);
                return;
            }
        };
        let text = label.peek().trim().to_owned();
        let request = CreateRequest {
            kind,
            label: (!text.is_empty()).then_some(text),
            ttl_hours: hours,
        };
        busy.set(true);
        message.set(String::new());
        authority.spawn(async move {
            match authority.post::<_, CreatedCode>(CODES_PATH, &request).await {
                Ok(created) => {
                    let now = crate::telemetry_dashboard::current_wallclock_ms();
                    let status = CodeStatus {
                        id: created.id.clone(),
                        kind: created.kind.clone(),
                        label: created.label.clone(),
                        state: "waiting".into(),
                        expires_at_ms: created.expires_at_ms,
                        expires_in_ms: created.expires_in_ms,
                        ..CodeStatus::default()
                    };
                    shown.set(Some(Shown {
                        deadline_ms: now + created.expires_in_ms,
                        created,
                        status,
                    }));
                }
                Err(error) => message.set(format!("Could not show a pairing code: {error}")),
            }
            busy.set(false);
        });
    };
    let cancel = move |_| {
        let Some(id) = shown.peek().as_ref().map(|s| s.created.id.clone()) else {
            return;
        };
        busy.set(true);
        authority.spawn(async move {
            match authority
                .post::<_, CodeStatus>(&format!("{CODES_PATH}/{id}/cancel"), &serde_json::json!({}))
                .await
            {
                Ok(status) if status.state == "claimed" => {
                    if let Some(s) = shown.write().as_mut() {
                        s.status = status;
                    }
                    refresh += 1;
                }
                Ok(_) => {
                    shown.set(None);
                    message.set("Pairing code cancelled.".into());
                }
                Err(error) => message.set(format!("Could not cancel the code: {error}")),
            }
            busy.set(false);
        });
    };
    let _ = tick();
    let now = crate::telemetry_dashboard::current_wallclock_ms();
    let paired = paired_tokens(&tokens.read());
    let chip_selected = choice_chip_style(&theme, true);
    let chip_idle = choice_chip_style(&theme, false);
    rsx! {
        style {{DEVICE_PAIRING_CSS}}
        section {class:"station-positions-admin device-pairing-admin","aria-label":"Pair extra hardware","data-device-pairing":"",
            h3 {"Pair extra hardware"}
            p {class:"station-location-hint","Give a device such as a test-fire data board its own access to this station: the station shows a one-time code and you enter it on the device. The device can only send data; it never runs sequences or controls the launch clock."}
            if kind_list.is_empty() {
                p {"This station pairs with no extra hardware."}
            } else if let Some(current) = shown.read().clone() {
                {
                    let state = current.status.state.clone();
                    let left = if state == "waiting" { current.deadline_ms - now } else { 0 };
                    let line = state_line(&current.status, &kind_label(&current.created.kind));
                    rsx! {
                        div {class:"device-pairing-code-box",role:"status","data-pairing-state":"{state}",
                            if state == "claimed" {
                                p {class:"device-pairing-paired","{line}"}
                                p {class:"station-location-hint","The device received its own upload token; it is listed under Paired devices below."}
                            } else {
                                p {class:"device-pairing-instructions","{current.created.instructions}"}
                                p {class:"device-pairing-code","aria-label":"Pairing code","data-pairing-code":"","{current.created.code}"}
                                if state == "waiting" {
                                    p {class:"station-location-hint","data-pairing-countdown":"","Valid for {countdown(left)} · single use · letters are not case sensitive"}
                                }
                                p {"{line}"}
                            }
                            div {class:"station-location-actions",
                                if state == "waiting" {
                                    button {r#type:"button",disabled:busy(),onclick:cancel,"Cancel"}
                                } else {
                                    button {r#type:"button",onclick:move |_|{shown.set(None);message.set(String::new());},
                                        if state == "claimed" {"Done"} else {"Show a new code"}
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                if kind_list.len() > MAX_BUTTON_CHOICES {
                    SettingSelect {label:"Hardware",test_id:"device-pairing-kind",value:chosen.read().clone(),
                        options:kind_list.iter().map(|k|SelectOption::new(k.kind.clone(),k.label.clone())).collect::<Vec<_>>(),
                        onchange:move |value:String|chosen.set(value)}
                } else {
                    div {class:"device-pairing-kinds",role:"group","aria-label":"Hardware",
                        for k in kind_list.iter() {
                            button {key:"{k.kind}",r#type:"button",aria_pressed:k.kind==*chosen.read(),
                                style:if k.kind==*chosen.read() {chip_selected.clone()} else {chip_idle.clone()},
                                onclick:{let value=k.kind.clone();move |_|chosen.set(value.clone())},
                                "{k.label}"}
                        }
                    }
                }
                if let Some(kind) = selected.as_ref() {
                    p {class:"station-location-hint","data-device-kind-description":"","{kind.description}"}
                }
                div {class:"device-pairing-fields",
                    label {"Label (optional)"
                        input {value:"{label}",maxlength:"64",placeholder:"Test stand laptop",oninput:move |e|label.set(e.value())}}
                    label {"Device access valid (days)"
                        super::form_controls::NumberWithUnit {quiet:true,integer:true,min:"1",max:"365",value:"{days}",oninput:move |raw:String|days.set(raw)}}
                }
                div {class:"station-location-actions",
                    button {r#type:"button",disabled:busy()||selected.is_none(),onclick:show_code,"Show pairing code"}
                }
            }
            if !message.read().is_empty() { p {role:"status",class:"station-location-hint","{message}"} }
            h4 {"Paired devices"}
            UploadTokenList {tokens:paired,aria_label:"Paired devices",empty:"No device is paired.",
                on_revoked:move |result:Result<(),String>|{
                    match result {
                        Ok(()) => message.set("Device access revoked.".into()),
                        Err(error) => message.set(format!("Could not revoke: {error}")),
                    }
                    refresh += 1;
                }}
            crate::telemetry_dashboard::RememberedDetails { section_id: "settings.pairing.manual_token", class:"device-pairing-advanced", summary: rsx! {"Advanced: issue an upload token by hand"},
                p {class:"station-location-hint","For a client that cannot pair: issue a token here and copy it into the client yourself."}
                UploadTokenAdmin {}
            }
        }
    }
}

const DEVICE_PAIRING_CSS: &str = r#"
.device-pairing-admin{display:grid;gap:10px;min-width:0}
.device-pairing-kinds{display:flex;flex-wrap:wrap;gap:8px}
.device-pairing-fields{display:flex;flex-wrap:wrap;gap:10px 16px;align-items:end}
.device-pairing-code-box{display:grid;gap:6px;padding:14px 16px;border:1px solid var(--gs26-border,#314156);border-radius:12px;background:var(--gs26-panel-alt-background,#142033)}
.device-pairing-code-box p{margin:0}
.device-pairing-code{font:700 clamp(24px,7.5vw,52px)/1.1 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;letter-spacing:.1em;white-space:nowrap;user-select:all}
.device-pairing-instructions{font-weight:600}
.device-pairing-paired{font-size:18px;font-weight:700}
.device-pairing-advanced>summary{font-weight:600}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_reads_minutes_and_seconds() {
        assert_eq!(countdown(300_000), "5:00");
        assert_eq!(countdown(61_001), "1:02");
        assert_eq!(countdown(999), "0:01");
        assert_eq!(countdown(-5), "0:00");
    }

    #[test]
    fn states_are_named_plainly() {
        let mut status = CodeStatus {
            state: "waiting".into(),
            ..Default::default()
        };
        assert!(state_line(&status, "HTFP test-fire data board").contains("Waiting for the HTFP"));
        status.state = "claimed".into();
        status.device_name = Some("HTFP test stand".into());
        assert_eq!(state_line(&status, "x"), "Paired: HTFP test stand");
        status.state = "expired".into();
        assert!(state_line(&status, "x").contains("expired"));
        status.state = "cancelled".into();
        status.reason = Some("Too many wrong codes".into());
        assert_eq!(state_line(&status, "x"), "Too many wrong codes");
    }

    #[test]
    fn the_device_access_lifetime_is_whole_days_up_to_a_year() {
        assert_eq!(ttl_hours("365"), Ok(8760));
        assert_eq!(ttl_hours(" 1 "), Ok(24));
        assert!(ttl_hours("0").is_err());
        assert!(ttl_hours("366").is_err());
        assert!(ttl_hours("1.5").is_err());
    }

    #[test]
    fn only_tokens_pairing_issued_are_paired_devices() {
        let manual = UploadToken {
            id: "a".into(),
            created_ms: 1,
            ..Default::default()
        };
        let paired = |id: &str, created_ms| UploadToken {
            id: id.into(),
            created_ms,
            paired: Some(Default::default()),
            ..Default::default()
        };
        let list = paired_tokens(&[manual, paired("old", 2), paired("new", 3)]);
        assert_eq!(
            list.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["new", "old"]
        );
    }
}

//! Pair the primary GroundStation and the RRLS from the UI, over their radio link.
//! The primary shows a one-time code; the RRLS's administrator enters it.
//! The code authenticates the key exchange, so nothing needs comparing.
use super::neutral_request_owner;
use dioxus::prelude::*;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct Peer {
    id: String,
    #[serde(default)]
    urls: Vec<String>,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct Exchange {
    /// `show_code` (primary), `joining` (RRLS), `saved` or `failed`.
    phase: String,
    /// The one-time code: primary only, administrators only.
    code: Option<String>,
    expires_in_ms: u64,
    /// Primary only: RRLS tries the code still allows.
    attempts_left: Option<u8>,
    peer_url: Option<String>,
    message: String,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct PrimaryLink {
    connected: bool,
    available: bool,
    #[serde(default)]
    reason: String,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct Status {
    role: String,
    paired: bool,
    source: Option<String>,
    error: Option<String>,
    #[serde(default)]
    peers: Vec<Peer>,
    fingerprint: Option<String>,
    restart_required: bool,
    can_manage: bool,
    radio_available: bool,
    unpair_available: bool,
    exchange: Option<Exchange>,
    primary_link: Option<PrimaryLink>,
}

fn other(role: &str) -> &'static str {
    if role == "rrls" {
        "primary GroundStation"
    } else {
        "RRLS"
    }
}
fn window_open(status: &Status) -> bool {
    status
        .exchange
        .as_ref()
        .is_some_and(|e| matches!(e.phase.as_str(), "show_code" | "joining"))
}
/// The headline state and its explanation, in plain terms.
fn summary(status: &Status) -> (String, String) {
    if let Some(error) = &status.error {
        return (
            "Not paired: the pairing is invalid".into(),
            format!("{error}. Login and normal operation run unpaired."),
        );
    }
    if !status.paired {
        return (
            "Not paired".into(),
            format!(
                "Without pairing the {} cannot send signed commands, sync settings or hand over sign-ins.",
                if status.role == "rrls" {
                    "RRLS"
                } else {
                    "pair"
                }
            ),
        );
    }
    let peer = status
        .peers
        .first()
        .map(|p| {
            let url = p
                .urls
                .first()
                .map(|u| format!(" at {u}"))
                .unwrap_or_default();
            format!(
                "{}{url}",
                if p.id == "rrls" {
                    "RRLS"
                } else {
                    "primary GroundStation"
                }
            )
        })
        .unwrap_or_else(|| other(&status.role).into());
    let mut detail = format!(
        "Paired with the {peer}. Identity {}.",
        status.fingerprint.as_deref().unwrap_or("unknown")
    );
    if status.source.as_deref() == Some("environment") {
        detail.push_str(" Set by GS_STATION_PAIRING_FILE.");
    }
    if let Some(link) = &status.primary_link {
        detail.push_str(if link.available {
            " The primary accepts signed requests."
        } else if link.connected {
            " The primary is heard but signed control is not available yet."
        } else {
            " The primary is not heard right now."
        });
    }
    if status.restart_required {
        detail.push_str(" Restart this station's service to activate the change.");
    }
    ("Paired".into(), detail)
}

fn send(
    authority: neutral_request_owner::Factory,
    mut status: Signal<Option<Status>>,
    mut message: Signal<String>,
    mut busy: Signal<bool>,
    path: &'static str,
    body: serde_json::Value,
    done: &'static str,
) {
    busy.set(true);
    authority.spawn(async move {
        match authority
            .post::<serde_json::Value, Status>(path, &body)
            .await
        {
            Ok(value) => {
                status.set(Some(value));
                message.set(done.into());
            }
            Err(error) => message.set(error),
        }
        busy.set(false);
    });
}

/// Pairing never asks for an address: each station advertises its own and
/// learns the other's over the radio exchange or LAN discovery.
fn start_body() -> serde_json::Value {
    serde_json::json!({})
}
/// The RRLS sends the code as typed; the station reads it case-insensitively.
fn join_body(code: &str) -> serde_json::Value {
    serde_json::json!({"code": code.trim()})
}
/// "4 min 35 s" / "35 s".
fn remaining(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}
fn tries(left: u8) -> String {
    format!("{left} {} left", if left == 1 { "try" } else { "tries" })
}

#[component]
pub(crate) fn StationPairingAdmin() -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut status = use_signal(|| None::<Status>);
    let mut message = use_signal(String::new);
    let busy = use_signal(|| false);
    let mut code = use_signal(String::new);
    let mut confirm_unpair = use_signal(|| false);
    use_future(move || {
        authority.run(async move {
            loop {
                match authority.get::<Status>("/api/station/pairing").await {
                    Ok(value) => {
                        let open = window_open(&value);
                        status.set(Some(value));
                        super::sequence_progress_host::delay(if open { 1_000 } else { 5_000 })
                            .await;
                    }
                    Err(error) => {
                        message.set(error);
                        super::sequence_progress_host::delay(5_000).await;
                    }
                }
            }
        })
    });
    let post = move |path: &'static str, body: serde_json::Value, done: &'static str| {
        send(authority, status, message, busy, path, body, done)
    };
    let Some(current) = status.read().clone() else {
        return rsx! {section {class:"station-positions-admin","aria-label":"Station pairing", h2 {"Station pairing"} p {"Loading…"} p {role:"status","{message}"}}};
    };
    let (headline, detail) = summary(&current);
    let open = window_open(&current);
    let rrls = current.role == "rrls";
    let peer_name = other(&current.role);
    let exchange = current.exchange.clone();
    let can_pair = current.can_manage && !current.paired && current.error.is_none() && !open;
    rsx! {
        section {class:"station-positions-admin station-pairing-admin","aria-label":"Station pairing",id:"gs26-station-pairing",
            onmounted:move |event| async move {
                if super::settings_navigation::take_station_pairing_scroll() {
                    let _ = event.data().scroll_to(ScrollBehavior::Smooth).await;
                }
            },
            h2 {"Station pairing"}
            p {strong {"{headline}"}}
            p {class:"station-location-hint","{detail}"}
            if let Some(e) = exchange.as_ref() {
                div {role:"status",class:"station-pairing-exchange",
                    p {"{e.message}"}
                    if let Some(code_text) = e.code.as_ref() {
                        p {class:"station-pairing-code","aria-label":"Pairing code","{code_text}"}
                        p {class:"station-location-hint",
                            "Read this code to the RRLS operator. Their administrator enters it under Station pairing on the RRLS. "
                            "Valid for {remaining(e.expires_in_ms)}"
                            if let Some(left) = e.attempts_left {", {tries(left)}"}
                            "."
                        }
                    } else if open && e.phase == "show_code" {
                        p {class:"station-location-hint","A pairing code is shown to administrators. Valid for {remaining(e.expires_in_ms)}."}
                    }
                }
            }
            if current.can_manage {
                if can_pair {
                    if !current.radio_available {
                        p {class:"station-location-hint","Pairing from the UI needs the GroundStation–RRLS radio role on this station."}
                    } else if rrls {
                        label {"Code from the primary"
                            input {"aria-label":"Code from the primary",placeholder:"XXXX-XXXX",autocomplete:"off",autocapitalize:"characters",spellcheck:"false",maxlength:"11",
                                value:code.read().clone(),disabled:*busy.read(),oninput:move|e|code.set(e.value())}}
                        div {class:"station-location-actions",
                            button {disabled:*busy.read() || code.read().trim().is_empty(),onclick:move |_|{
                                let typed = code.read().clone();
                                // The code is single use; do not keep it on the page.
                                code.set(String::new());
                                post("/api/station/pairing/join",join_body(&typed),"Using the code with the primary.");
                            },"Pair"}
                        }
                        p {class:"station-location-hint","On the primary GroundStation, an administrator selects Show a pairing code under Station pairing. Enter that code here within five minutes. The stations talk over the radio, so this RRLS must hear the primary."}
                    } else {
                        div {class:"station-location-actions",
                            button {disabled:*busy.read(),onclick:move |_|{
                                post("/api/station/pairing/start",start_body(),"Pairing code shown.");
                            },"Show a pairing code"}
                        }
                        p {class:"station-location-hint","The {peer_name}'s administrator enters the code on the {peer_name} within five minutes. The stations talk over the radio, so the RRLS must hear the primary."}
                    }
                }
                if open {
                    div {class:"station-location-actions",
                        button {disabled:*busy.read(),onclick:move |_|post("/api/station/pairing/cancel",serde_json::json!({}),"Pairing cancelled; nothing was saved on this station."),"Cancel"}
                    }
                }
                if current.unpair_available {
                    div {class:"station-location-actions",
                        if *confirm_unpair.read() {
                            p {class:"station-location-hint","Unpairing deletes this station's identity. Signed control, sync and portable sign-ins stop; sessions signed with it must sign in again. Unpair the {peer_name} too."}
                            button {onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:*busy.read(),onclick:move |_|confirm_unpair.set(false),"Keep pairing"}
                            button {disabled:*busy.read(),onclick:move |_|{confirm_unpair.set(false);post("/api/station/pairing/unpair",serde_json::json!({}),"Unpaired. Restart this station's service to stop paired features.");},"Unpair this station"}
                        } else {
                            button {disabled:*busy.read(),onclick:move |_|confirm_unpair.set(true),"Unpair…"}
                        }
                    }
                }
            } else if !current.paired {
                p {class:"station-location-hint","An application administrator can pair this station."}
            }
            p {role:"status","{message}"}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_contract::decode;
    fn parse(json: &str) -> Status {
        serde_json::from_str(json).unwrap()
    }
    #[test]
    fn starting_pairing_sends_no_address_and_joining_sends_only_the_code() {
        assert_eq!(super::start_body(), serde_json::json!({}));
        assert_eq!(
            super::join_body(" 7k3m-9qxa "),
            serde_json::json!({"code": "7k3m-9qxa"})
        );
        assert_eq!(remaining(275_000), "4 min 35 s");
        assert_eq!(remaining(35_400), "35 s");
        assert_eq!(tries(1), "1 try left");
        assert_eq!(tries(3), "3 tries left");
    }
    #[test]
    fn states_are_named_plainly_and_broken_pairing_is_not_paired() {
        let unpaired = parse(
            r#"{"role":"rrls","paired":false,"source":null,"error":null,"peers":[],"fingerprint":null,"restart_required":false,"can_manage":true,"radio_available":true,"unpair_available":false,"exchange":null,"primary_link":{"connected":true,"available":false,"reason":""}}"#,
        );
        assert_eq!(summary(&unpaired).0, "Not paired");
        assert!(!window_open(&unpaired));
        let broken = parse(
            r#"{"role":"primary","paired":false,"source":"ui","error":"invalid station pairing identity","peers":[],"fingerprint":null,"restart_required":false,"can_manage":true,"radio_available":true,"unpair_available":true,"exchange":null,"primary_link":null}"#,
        );
        let (head, detail) = summary(&broken);
        assert!(head.starts_with("Not paired"));
        assert!(detail.contains("run unpaired"));
        assert_eq!(other("primary"), "RRLS");
        assert_eq!(other("rrls"), "primary GroundStation");
    }
    /// The station's real pairing statuses (contract fixtures).
    #[test]
    fn backend_pairing_statuses_decode_and_read_plainly() {
        let shown: Status = decode("station-pairing/primary-show-code");
        assert!(window_open(&shown));
        let e = shown.exchange.as_ref().unwrap();
        assert_eq!(e.phase, "show_code");
        assert_eq!(e.code.as_deref(), Some("7K3M-9QXA"));
        assert_eq!(e.attempts_left, Some(3));
        let viewer: Status = decode("station-pairing/primary-show-code-viewer");
        assert!(!viewer.can_manage);
        assert_eq!(viewer.exchange.as_ref().unwrap().code, None, "admins only");
        let failed_try: Status = decode("station-pairing/primary-attempt-failed");
        assert!(window_open(&failed_try));
        assert_eq!(failed_try.exchange.unwrap().attempts_left, Some(2));
        let joining: Status = decode("station-pairing/rrls-joining");
        assert_eq!(joining.role, "rrls");
        assert!(window_open(&joining));
        assert_eq!(joining.exchange.as_ref().unwrap().code, None);
        let rrls_failed: Status = decode("station-pairing/rrls-failed");
        assert!(!window_open(&rrls_failed), "the code can be entered again");
        assert!(
            rrls_failed
                .exchange
                .unwrap()
                .message
                .contains("did not match")
        );
        let unpaired: Status = decode("station-pairing/primary-unpaired");
        assert_eq!(summary(&unpaired).0, "Not paired");
        let saved: Status = decode("station-pairing/primary-saved");
        assert!(!window_open(&saved));
        let (head, detail) = summary(&saved);
        assert_eq!(head, "Paired");
        assert!(detail.contains("RRLS at http://rrls.local:3000"));
        assert!(detail.contains(saved.fingerprint.as_deref().unwrap()));
        assert!(detail.contains("Restart"));
    }
}

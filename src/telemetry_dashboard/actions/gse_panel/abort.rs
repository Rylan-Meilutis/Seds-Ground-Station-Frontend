//! Tank sensor faults and clearing a GSE abort.
use super::*;

/// Operator text for a tank pressure sensor fault from `/api/gse/status`
/// (`overpressure.sensor`): an implausible step (typically an unconnected,
/// floating transducer) or a Valve Board sensor report. Never an overpressure.
pub(in crate::telemetry_dashboard::actions) fn tank_sensor_fault(
    overpressure: &serde_json::Value,
) -> Option<String> {
    let sensor = &overpressure["sensor"];
    if !sensor["fault"].as_bool().unwrap_or(false) {
        return None;
    }
    let detail = sensor["message"]
        .as_str()
        .unwrap_or("Tank pressure sensor fault.")
        .to_string();
    Some(if sensor["settling"].as_bool().unwrap_or(false) {
        format!(
            "{detail} Readings are settling; overpressure protection ignores them until they do."
        )
    } else {
        detail
    })
}

/// Shown while the tank pressure sensor is implausible, invalid or stale. A
/// warning, not an overpressure: nothing was commanded.
#[component]
pub(in crate::telemetry_dashboard::actions) fn TankSensorFault(detail: String) -> Element {
    if detail.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { role:"status", style:"display:grid;gap:6px;justify-items:start;padding:10px 14px;border:1px solid #d39e00;border-radius:10px;background:#3a2e08;color:#ffe9a8;",
            strong { "Tank pressure sensor implausible / not connected" }
            p { style:"margin:0;max-width:60ch;", "{detail}" }
            p { style:"margin:0;max-width:60ch;font-size:12px;", "Check the tank pressure transducer connection. This is not an overpressure and no valve was moved." }
        }
    }
}

#[cfg(test)]
mod tank_sensor_fault_tests {
    #[test]
    fn sensor_fault_is_shown_only_when_reported() {
        assert_eq!(
            super::tank_sensor_fault(&serde_json::json!({"latched":false})),
            None
        );
        assert_eq!(
            super::tank_sensor_fault(&serde_json::json!({"sensor":{"fault":false,"message":null}})),
            None
        );
        let shown = super::tank_sensor_fault(&serde_json::json!({"sensor":{"fault":true,"settling":true,
            "message":"Tank pressure sensor implausible or not connected: valve-board reading jumped 0 -> 1038 psi in 20 ms."}})).unwrap();
        assert!(
            shown.starts_with("Tank pressure sensor implausible or not connected")
                && shown.contains("settling"),
            "{shown}"
        );
        let board = super::tank_sensor_fault(&serde_json::json!({"sensor":{"fault":true,"settling":false,
            "message":"Valve Board: tank pressure sensor stale; overpressure protection has no reading."}})).unwrap();
        assert!(!board.contains("settling"));
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn ClearGseAbort() -> Element {
    let mut confirming = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut confirmation_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let alive = super::super::recording_download::use_export_lifetime();
    let opening_alive = alive.clone();
    let watching_alive = alive.clone();
    use_future(move || {
        let alive = watching_alive.clone();
        async move {
            loop {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if confirmation_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    confirmation_owner.set(None);
                    confirming.set(false);
                    busy.set(false);
                    message.set("Station, login or connection changed. Review a new clear-abort confirmation.".into());
                }
                delay().await;
            }
        }
    });
    rsx! {
        div { style: "display:grid;gap:8px;justify-items:start;",
            button {
                r#type:"button",
                disabled: *busy.read() || !auth::can_send_command("ValveSelfTest"),
                onclick: move |_| {
                    if !opening_alive.load(Ordering::Acquire) || *busy.peek() || !auth::can_send_command("ValveSelfTest") {return;}
                    match capture_fill_owner(opening_alive.clone()) {
                        Ok(owner) => {confirmation_owner.set(Some(owner)); confirming.set(true); message.set(String::new());},
                        Err(error) => message.set(error),
                    }
                },
                "Clear GSE abort"
            }
            if !auth::can_send_command("ValveSelfTest") {
                super::super::disabled_reason::DisabledReason {reason:Some(auth::primary_proxy_unavailable_reason("ValveSelfTest").unwrap_or_else(||"Requires command permission.".to_string())),control:"clear-gse-abort".to_string()}
            }
            if *confirming.read() {
                p { style:"margin:0;max-width:48ch;", "Confirm the system is safe. This clears the ground station operation abort, returns it to Idle and resets operation checks. It does not clear individual board aborts or command outputs. In Connectivity → Board state and recovery, request fresh status and use Recover Abort for boards that support it. Unsupported or unavailable board recovery requires local servicing." }
                div { style:"display:flex;gap:8px;flex-wrap:wrap;",
                    button {r#type:"button",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:*busy.read(),onclick:move |_|{confirming.set(false);confirmation_owner.set(None);},"Cancel"}
                    button { r#type:"button", disabled:*busy.read(), onclick:move |_| {
                        if !alive.load(Ordering::Acquire) || *busy.peek() || !auth::can_send_command("ValveSelfTest") {return;}
                        let Some(owner) = confirmation_owner.peek().clone().filter(|owner| owner.is_current()) else {
                            confirming.set(false);
                            confirmation_owner.set(None);
                            message.set("Station, login or connection changed. Review a new clear-abort confirmation.".into());
                            return;
                        };
                        let request = super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/abort/clear", &serde_json::json!({}), Ok(owner.clone()));
                        let alive = alive.clone();
                        busy.set(true);
                        spawn(async move {
                            let result = request.await;
                            if !alive.load(Ordering::Acquire) {return;}
                            if !owner.is_current() {return;}
                            match result {
                                Ok(value) => {confirming.set(false);confirmation_owner.set(None);message.set(clear_abort_result_message(&value).into());},
                                Err(error) => message.set(error),
                            }
                            busy.set(false);
                        });
                    }, "Confirm clear abort" }
                }
            }
            if !message.read().is_empty() {p {role:"status",style:"margin:0;","{message}"}}
        }
    }
}

/// The primary answers `{"cleared":true}`; an RRLS answers with the status of
/// its request to the primary, which is not yet a cleared abort.
pub(super) fn clear_abort_result_message(value: &serde_json::Value) -> &'static str {
    if value["cleared"].as_bool() == Some(true) {
        "GSE abort cleared. Repeat operation checks before filling."
    } else {
        "Clear-abort request sent to the primary. Check the primary's GSE state; it is not confirmed here."
    }
}

#[cfg(test)]
mod clear_abort_message_tests {
    #[test]
    fn launch_block_reason_uses_the_station_reason() {
        use super::{ActionPolicyMsg, launch_block_reason};
        let policy: ActionPolicyMsg = serde_json::from_value(serde_json::json!({"key_enabled":true,"software_buttons_enabled":true,"controls":[
            {"cmd":"Launch","enabled":false,"blink":"none","actuated":null,"disabled_reason":"Launch is locked after the last attempt. Use Reset all boards to unlock it."}]})).unwrap();
        assert_eq!(
            launch_block_reason(&policy).as_deref(),
            Some("Launch is locked after the last attempt. Use Reset all boards to unlock it.")
        );
        let open: ActionPolicyMsg = serde_json::from_value(
            serde_json::json!({"key_enabled":true,"software_buttons_enabled":true,"controls":[
            {"cmd":"Launch","enabled":true,"blink":"none","actuated":null}]}),
        )
        .unwrap();
        assert!(launch_block_reason(&open).is_none());
    }
    #[test]
    fn rrls_request_is_not_reported_as_cleared() {
        assert!(
            super::clear_abort_result_message(&serde_json::json!({"cleared":true}))
                .starts_with("GSE abort cleared")
        );
        let proxied =
            serde_json::json!({"pending":{"operation":"ClearGseAbort","phase":"pending_primary"}});
        assert!(super::clear_abort_result_message(&proxied).contains("not confirmed"));
    }
}

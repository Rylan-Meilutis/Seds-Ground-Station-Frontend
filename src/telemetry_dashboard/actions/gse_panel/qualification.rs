//! Physical panel status, qualification, HITL nitrogen override and overpressure acknowledge.
use super::*;

#[component]
pub(in crate::telemetry_dashboard::actions) fn PhysicalPanelStatus(
    status: Signal<serde_json::Value>,
) -> Element {
    let value = status.read();
    let Some(panel) = value.get("physical_panel") else {
        return rsx! {};
    };
    let controls = panel["controls"].as_array().cloned().unwrap_or_default();
    let key = if panel["key_enabled"].as_bool() == Some(true) {
        "Enabled"
    } else {
        "Locked"
    };
    rsx! {
        crate::telemetry_dashboard::RememberedDetails { section_id: "gse.physical_panel.{key}", class:"gs26-physical-panel", summary_style: "cursor:pointer;min-height:44px;display:flex;align-items:center;", summary: rsx! {"Physical panel · {key}"},
            div {style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(180px,100%),1fr));gap:8px;",
                for control in controls {
                    {let enabled=control["enabled"].as_bool()==Some(true);
                    let active=control["actuated"].as_bool();
                    let blink=serde_json::from_value::<super::super::BlinkMode>(control["blink"].clone()).unwrap_or(super::super::BlinkMode::None);
                    let animation=super::super::blink::action_animation_style(enabled,blink,active);
                    let blinking=enabled && control["blink"].as_str().is_some_and(|s|s!="none");
                    let state=if !enabled {"Locked"}else if blinking {"Blinking"}else if active==Some(true) {"Active"}else {"Ready"};
                    let color=if !enabled {"#8390a0"}else if active==Some(true) {"#62d99c"}else {"#77bcff"};
                    rsx! {
                        div {style:"border:1px solid #526579;border-radius:8px;padding:10px;display:grid;gap:5px;min-width:0;",
                            strong {"{control[\"physical\"].as_str().unwrap_or(\"Control\")}"}
                            span {style:"overflow-wrap:anywhere;","{control[\"action\"].as_str().unwrap_or(\"Unknown\")}"}
                            span {style:"color:{color};font-size:12px;{animation}","● {state}"}
                        }
                    }}
                }
            }
            ControlHelp {title:"physical panel feedback",paragraphs:vec![
                "Each tile shows the physical button label, its current mapped action and the backend's requested indicator state.".into(),
                "This mirrors the panel mapping; it does not measure physical lamps or prove valve movement. Use fresh board confirmations for valve state.".into()
            ]}
        }
    }
}

// Reuse the existing policy at the actual opening/confirmation gesture, so a
// stale rendered enabled button cannot authorize a changed operation state.
pub(super) fn qualification_access(
    value: &serde_json::Value,
    disabled: bool,
    busy: bool,
) -> (bool, bool) {
    let Some(qualification) = value.get("qualification") else {
        return (false, false);
    };
    let can_reset = qualification_reset_reason(
        value,
        disabled,
        busy,
        auth::can_send_command("ValveSelfTest"),
    )
    .is_none();
    let can_override = can_reset
        && auth::can_send_command("NitrogenTest")
        && value["topology_stable"].as_bool() == Some(true)
        && qualification["fault"].as_str().is_none()
        && value["storage_error"].is_null()
        && value["mission_stage"].as_str().unwrap_or("idle") == "idle"
        && qualification["self_test"].as_bool() == Some(true)
        && qualification["nitrogen_test"].as_bool() != Some(true)
        && qualification["nitrogen_override"]["operator"]
            .as_str()
            .is_none();
    (can_reset, can_override)
}

/// Why "Reset operation checks" is unavailable, or None when it can open.
pub(in crate::telemetry_dashboard::actions) fn qualification_reset_reason(
    value: &serde_json::Value,
    disabled: bool,
    busy: bool,
    permitted: bool,
) -> Option<String> {
    super::super::disabled_reason::first_reason(&[
        (
            value.get("qualification").is_none(),
            "Operation check status is unavailable.",
        ),
        (disabled, "Actions Disabled is on (header toggle)."),
        (!permitted, "Not permitted by your account."),
        (
            !value["request_gate"]["flight_state"]
                .as_str()
                .is_some_and(|s| matches!(s, "Startup" | "Idle")),
            "Only in Startup or Idle.",
        ),
        (busy, "Waiting for the current request."),
    ])
}

#[cfg(test)]
mod reason_tests {
    #[test]
    fn reset_operation_checks_says_why_it_is_disabled() {
        let idle = serde_json::json!({"qualification":{},"request_gate":{"flight_state":"Idle"}});
        assert_eq!(
            super::qualification_reset_reason(&idle, false, false, true),
            None
        );
        let reason = |value: &serde_json::Value, disabled, busy, permitted| {
            super::qualification_reset_reason(value, disabled, busy, permitted).unwrap()
        };
        assert_eq!(
            reason(&serde_json::json!({}), false, false, true),
            "Operation check status is unavailable."
        );
        assert_eq!(
            reason(&idle, true, false, true),
            "Actions Disabled is on (header toggle)."
        );
        assert_eq!(
            reason(&idle, false, false, false),
            "Not permitted by your account."
        );
        let fill = serde_json::json!({"qualification":{},"request_gate":{"flight_state":"Fill"}});
        assert_eq!(
            reason(&fill, false, false, true),
            "Only in Startup or Idle."
        );
        assert_eq!(
            reason(&idle, false, true, true),
            "Waiting for the current request."
        );
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn QualificationStatus(
    status: Signal<serde_json::Value>,
    disabled: bool,
) -> Element {
    let mut confirm = use_signal(|| false);
    let mut override_open = use_signal(|| false);
    let mut override_reason = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut reset_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let mut override_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let mut pending_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let alive = super::super::recording_download::use_export_lifetime();
    let reset_open_alive = alive.clone();
    let override_open_alive = alive.clone();
    let reset_confirm_alive = alive.clone();
    let override_confirm_alive = alive.clone();
    use_future(move || {
        let alive = alive.clone();
        async move {
            loop {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                let mut retired = false;
                if reset_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    reset_owner.set(None);
                    confirm.set(false);
                    retired = true;
                }
                if override_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    override_owner.set(None);
                    override_open.set(false);
                    retired = true;
                }
                // An inactive dialog must not clear another, newer pending request.
                if pending_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    pending_owner.set(None);
                    busy.set(false);
                    retired = true;
                }
                if retired {
                    message.set("Station, login or connection changed. Review a new qualification confirmation.".into());
                }
                delay().await;
            }
        }
    });
    let value = status.read().clone();
    let Some(qualification) = value.get("qualification") else {
        return rsx! {};
    };
    let fault = qualification["fault"].as_str().map(str::to_string);
    let stable = value["topology_stable"].as_bool() == Some(true);
    let mission_stage = value["mission_stage"]
        .as_str()
        .unwrap_or("idle")
        .to_string();
    let override_actor = qualification["nitrogen_override"]["operator"]
        .as_str()
        .map(str::to_string);
    let (can_reset, can_override) = qualification_access(&value, disabled, *busy.read());
    let qd_label = value["qd"].as_str().unwrap_or("Waiting for QD").to_string();
    rsx! {
        section {"aria-label":"Operational qualification",class:"gs26-qualification",
            style:"padding:12px;border:1px solid #526579;border-radius:10px;display:grid;gap:12px;",
            div {"aria-label":"Mission workflow",style:"display:flex;gap:8px;flex-wrap:wrap;",
                for (key,label) in [("idle","Idle"),("fill","Fill"),("armed","Armed"),("fire","Fire")] {
                    span {"aria-current":if mission_stage==key {"step"}else{"false"},style:if mission_stage==key {"padding:6px 10px;border-radius:8px;background:#69b4ce;color:#071018;font-weight:700;"}else{"padding:6px 10px;border-radius:8px;background:#172b3a;color:#a6b5c8;"},"{label}"}
                }
            }
            strong {"Operation checks"}
            div {style:"display:flex;gap:10px;flex-wrap:wrap;",
                for (key,label) in [("self_test","Valve test"),("nitrogen_test","Nitrogen test"),("fill_target","Fill target")] {
                    span {style:"padding:6px 10px;border-radius:8px;background:#172b3a;color:#edf3fa;",
                        if key=="nitrogen_test" && override_actor.is_some() {"⚠ Cold flow overridden"}else if qualification[key].as_bool()==Some(true) {"✓ {label}"}else{"○ {label}"}
                    }
                }
            }
            if let Some(actor)=override_actor {p {style:"margin:0;color:#e6b85c;","Cold-flow override by {actor}"}}
            if can_override {button {style:"min-height:44px;justify-self:start;",onclick:move |_|{
                if !override_open_alive.load(Ordering::Acquire) || !qualification_access(&status.peek(), disabled, *busy.peek()).1 {return;}
                match capture_fill_owner(override_open_alive.clone()) {
                    Ok(owner) => {override_owner.set(Some(owner));override_open.set(true);override_reason.set(String::new());message.set(String::new());},
                    Err(error) => message.set(error),
                }
            },"Override cold-flow requirement"}}
            if !stable {p {role:"status",style:"margin:0;color:#e6b85c;","Waiting for stable fill-system connections"}}
            if let Some(fault)=fault {p {role:"alert",style:"margin:0;color:#ff8f8f;","Safety fault: {fault}. Recover to Idle and reset checks."}}
            if let Some(error)=value["storage_error"].as_str() {p {role:"alert","Checks cannot be saved: {error}"}}
            if value["launch_queued"].as_bool()==Some(true) {p {role:"status","Launch queued · {qd_label}"}}
            button {style:"min-height:44px;justify-self:start;",disabled:!can_reset,onclick:move |_|{
                if !reset_open_alive.load(Ordering::Acquire) || !qualification_access(&status.peek(), disabled, *busy.peek()).0 {return;}
                match capture_fill_owner(reset_open_alive.clone()) {
                    Ok(owner) => {reset_owner.set(Some(owner));confirm.set(true);message.set(String::new());},
                    Err(error) => message.set(error),
                }
            },"Reset operation checks"}
            super::super::disabled_reason::DisabledReason {subject:"Reset".to_string(),reason:auth::primary_proxy_unavailable_reason("ValveSelfTest").filter(|_|!can_reset).or_else(||qualification_reset_reason(&value,disabled,*busy.read(),auth::can_send_command("ValveSelfTest"))),control:"reset-operation-checks".to_string()}
            p {role:"status",style:"margin:0;","{message}"}
            if *override_open.read() {
                div {style:"position:fixed;inset:0;background:#000a;z-index:6000;display:grid;place-items:center;padding:20px;",
                    div {class:"gs26-modal",role:"dialog","aria-modal":"true","aria-label":"Override nitrogen cold flow",
                        style:"background:var(--gs26-panel-background,#122231);color:var(--gs26-app-text,#edf3fa);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:20px;width:min(100%,420px);box-sizing:border-box;display:grid;gap:16px;",
                        h3 {style:"margin:0;","Override cold-flow requirement?"}
                        p {style:"margin:0;","This records an operator override, not a passed test. Fresh pressure, valve and connection checks still apply."}
                        label {"Reason" textarea {"aria-label":"Cold-flow override reason",maxlength:"500",value:override_reason(),oninput:move |event|override_reason.set(event.value()),style:"width:100%;min-height:88px;box-sizing:border-box;"}}
                        div {style:"display:flex;gap:12px;flex-wrap:wrap;",
                            button {onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:*busy.read(),onclick:move |_|{if *busy.peek() {return;} override_open.set(false);override_owner.set(None);},"Cancel override"}
                            button {class:"gs26-modal-danger",disabled:!can_override||override_reason.read().trim().is_empty(),onclick:move |_|{
                                if !override_confirm_alive.load(Ordering::Acquire) || !qualification_access(&status.peek(), disabled, *busy.peek()).1 {return;}
                                let reason=override_reason.peek().trim().to_string();if reason.is_empty() {return;}
                                let Some(owner)=override_owner.peek().clone().filter(|owner| owner.is_current()) else {
                                    override_open.set(false);override_owner.set(None);
                                    message.set("Station, login or connection changed. Review a new qualification confirmation.".into());return;
                                };
                                let request=super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/cold-flow/override",&serde_json::json!({"reason":reason}),Ok(owner.clone()));
                                let alive=override_confirm_alive.clone();pending_owner.set(Some(owner.clone()));busy.set(true);
                                spawn(async move {
                                    let result=request.await;
                                    if !alive.load(Ordering::Acquire) || !owner.is_current() {return;}
                                    pending_owner.set(None);
                                    match result {
                                        Ok(_)=>{message.set("Cold-flow override saved".into());override_open.set(false);override_owner.set(None);},
                                        Err(error)=>message.set(error),
                                    }
                                    busy.set(false);
                                });
                            },"Confirm override"}
                        }
                    }
                }
            }
            if *confirm.read() {
                div {style:"position:fixed;inset:0;background:#000a;z-index:6000;display:grid;place-items:center;padding:20px;",
                    div {class:"gs26-modal",role:"dialog","aria-modal":"true","aria-label":"Reset operation checks",
                        style:"background:var(--gs26-panel-background,#122231);color:var(--gs26-app-text,#edf3fa);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:20px;max-width:420px;display:grid;gap:16px;",
                        h3 {style:"margin:0;","Reset operation checks?"}
                        p {style:"margin:0;","Valve test, nitrogen test and fill qualification will be cleared. Outputs will not be actuated."}
                        div {style:"display:flex;gap:12px;flex-wrap:wrap;",
                            button {onmounted:move|event|async move{let _=event.data().set_focus(true).await;},style:"min-height:44px;",disabled:*busy.read(),onclick:move |_|{if *busy.peek() {return;} confirm.set(false);reset_owner.set(None);},"Cancel"}
                            button {class:"gs26-modal-danger",style:"min-height:44px;",disabled:!can_reset,onclick:move |_| {
                                if !reset_confirm_alive.load(Ordering::Acquire) || !qualification_access(&status.peek(), disabled, *busy.peek()).0 {return;}
                                let Some(owner)=reset_owner.peek().clone().filter(|owner| owner.is_current()) else {
                                    confirm.set(false);reset_owner.set(None);
                                    message.set("Station, login or connection changed. Review a new qualification confirmation.".into());return;
                                };
                                let request=super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/qualification/reset",&serde_json::json!({}),Ok(owner.clone()));
                                let alive=reset_confirm_alive.clone();pending_owner.set(Some(owner.clone()));busy.set(true);
                                spawn(async move {
                                    let result=request.await;
                                    if !alive.load(Ordering::Acquire) || !owner.is_current() {return;}
                                    pending_owner.set(None);
                                    match result {
                                        Ok(_)=>{message.set("Operation checks reset".into());confirm.set(false);reset_owner.set(None);},
                                        Err(error)=>message.set(error),
                                    }
                                    busy.set(false);
                                });
                            },"Confirm reset"}
                        }
                    }
                }
            }
        }
    }
}

/// Remains available while aborted, including when normal sequence controls lock.
/// Shown while the station latches a tank overpressure. Acknowledging commands
/// nothing; the station refuses it unless a fresh Valve Board pressure is below
/// the relief limit, and it also acknowledges the Valve Board's relief hold.
/// HITL: an operator who knows the tank is good skips the nitrogen test and
/// goes straight to fill. The station decides availability and says why not.
#[component]
pub(in crate::telemetry_dashboard::actions) fn HitlNitrogenOverride(
    status: Signal<serde_json::Value>,
    disabled: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let mut reason = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut owner = use_signal(|| None::<Rc<ExportOwner>>);
    let alive = super::super::recording_download::use_export_lifetime();
    let open_alive = alive.clone();
    let confirm_alive = alive.clone();
    let value = status.read().clone();
    let Some(state) = value.get("nitrogen_override").cloned() else {
        return rsx! {};
    };
    let permitted = !disabled && auth::can_send_command("NitrogenTest");
    let available = state["available"].as_bool() == Some(true) && permitted;
    let blocked = state["blocked_reason"].as_str().map(str::to_string);
    let blocked_title = blocked
        .clone()
        .map(|b| format!("Override unavailable: {b}."))
        .unwrap_or_default();
    rsx! {
        section {"aria-label":"Nitrogen test override",class:"gs26-action-cell",
            if state["active"].as_bool() == Some(true) {
                p {class:"gs26-status-line","Nitrogen test overridden; fill is available."}
            } else {
                button {r#type:"button",class:"gs26-action-control gs26-action-card",disabled:!available||*busy.read(),title:"{blocked_title}",onclick:move |_|{
                    if !open_alive.load(Ordering::Acquire) {return;}
                    match capture_fill_owner(open_alive.clone()) {
                        Ok(captured) => {owner.set(Some(captured));open.set(true);reason.set(String::new());message.set(String::new());},
                        Err(error) => message.set(error),
                    }
                },span{class:"gs26-action-name","Override nitrogen test…"}span{class:"gs26-action-badge","data-empty":if available {"true"},"Disabled"}}
                // The station's own block reason, briefly, at the control.
                if let Some(blocked)=blocked.filter(|_|!disabled&&permitted) {p {role:"status",class:"gs-disabled-reason","Unavailable: {blocked}."}}
            }
            if !message.read().is_empty() {p {role:"status",style:"margin:0;","{message}"}}
            if *open.read() {
                div {style:"position:fixed;inset:0;background:#000a;z-index:6000;display:grid;place-items:center;padding:20px;",
                    div {class:"gs26-modal",role:"dialog","aria-modal":"true","aria-label":"Override nitrogen test",
                        style:"background:var(--gs26-panel-background,#122231);color:var(--gs26-app-text,#edf3fa);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:20px;width:min(100%,420px);box-sizing:border-box;display:grid;gap:12px;",
                        h3 {style:"margin:0;","Skip the nitrogen test?"}
                        p {style:"margin:0;","For a tank you know is good. Fill's pressure, valve and interlock checks still apply."}
                        label {"Reason" textarea {"aria-label":"Nitrogen test override reason",maxlength:"500",value:reason(),oninput:move |event|reason.set(event.value()),style:"width:100%;min-height:72px;box-sizing:border-box;"}}
                        div {style:"display:flex;gap:12px;flex-wrap:wrap;",
                            button {onmounted:move|event|async move{let _=event.data().set_focus(true).await;},disabled:*busy.read(),onclick:move |_|{if *busy.peek() {return;} open.set(false);owner.set(None);},"Cancel"}
                            button {class:"gs26-modal-danger",disabled:*busy.read()||reason.read().trim().is_empty(),onclick:move |_|{
                                if !confirm_alive.load(Ordering::Acquire) {return;}
                                let text=reason.peek().trim().to_string();if text.is_empty() {return;}
                                let Some(captured)=owner.peek().clone().filter(|o| o.is_current()) else {
                                    open.set(false);owner.set(None);
                                    message.set("Station, login or connection changed. Open the override again.".into());return;
                                };
                                let request=super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/cold-flow/override",&serde_json::json!({"reason":text}),Ok(captured.clone()));
                                let alive=confirm_alive.clone();busy.set(true);
                                spawn(async move {
                                    let result=request.await;
                                    if !alive.load(Ordering::Acquire) || !captured.is_current() {return;}
                                    match result {
                                        Ok(_)=>{message.set("Nitrogen test overridden. Fill is available.".into());open.set(false);owner.set(None);},
                                        Err(error)=>message.set(error),
                                    }
                                    busy.set(false);
                                });
                            },"Skip nitrogen test"}
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard::actions) fn OverpressureAcknowledge(
    latched: bool,
    peak_psi: Option<f64>,
    detail: String,
) -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let alive = super::super::recording_download::use_export_lifetime();
    if !latched && message.read().is_empty() {
        return rsx! {};
    }
    let peak = peak_psi
        .map(|p| format!("{p:.0} psi"))
        .unwrap_or_else(|| "unknown".into());
    let permitted = auth::can_send_command("CancelFill");
    rsx! {
        div { role:"alert", style:"display:grid;gap:8px;justify-items:start;padding:12px 14px;border:1px solid #c0392b;border-radius:10px;background:#3a1512;color:#ffd6d0;",
            if latched {
                strong { "Tank overpressure latched · peak {peak}" }
                if !detail.is_empty() { p { style:"margin:0;max-width:60ch;", "{detail}" } }
                p { style:"margin:0;max-width:60ch;font-size:12px;", "Launch and fill stay blocked until this is acknowledged. The station accepts it only with a fresh Valve Board reading below the relief pressure, and it also releases the Valve Board relief hold. No valve is moved. Then use Reset all boards to clear board aborts." }
                button { r#type:"button", disabled: *busy.read() || !permitted,
                    onclick: move |_| {
                        if !alive.load(Ordering::Acquire) || *busy.peek() || !auth::can_send_command("CancelFill") {return;}
                        let owner = match capture_fill_owner(alive.clone()) { Ok(owner) => owner, Err(error) => {message.set(error); return;} };
                        let request = super::super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/gse/overpressure/acknowledge", &serde_json::json!({}), Ok(owner.clone()));
                        let alive = alive.clone();
                        busy.set(true);
                        spawn(async move {
                            let result = request.await;
                            if !alive.load(Ordering::Acquire) || !owner.is_current() {return;}
                            match result {
                                Ok(_) => message.set("Overpressure acknowledged. Valves unchanged. Use Reset all boards to clear board aborts.".into()),
                                Err(error) => message.set(error),
                            }
                            busy.set(false);
                        });
                    },
                    "Acknowledge overpressure"
                }
                if !permitted { p { style:"margin:0;font-size:12px;", "Requires permission to send fill commands." } }
            }
            if !message.read().is_empty() { p { role:"status", style:"margin:0;", "{message}" } }
        }
    }
}

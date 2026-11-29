//! Flight setup DTOs, network UTC controls and request-gate diagnostics.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct KalmanFilterConstants {
    pub(super) process_position_variance: f32,
    pub(super) process_velocity_variance: f32,
    pub(super) accel_variance: f32,
    pub(super) baro_altitude_variance: f32,
    pub(super) gps_altitude_variance: f32,
    pub(super) gps_velocity_variance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct FlightProfileConfig {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) wind_level: u8,
    pub(super) kalman: KalmanFilterConstants,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct FlightSetupConfig {
    pub(super) version: u32,
    pub(super) selected_profile_id: String,
    pub(super) profiles: Vec<FlightProfileConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct FlightSetupApplyResponse {
    pub(super) selected_profile_id: String,
    pub(super) wind_level: u8,
    pub(super) payload_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct EmptyApplyReq {}

pub(super) fn selected_profile(cfg: &FlightSetupConfig) -> Option<&FlightProfileConfig> {
    cfg.profiles
        .iter()
        .find(|profile| profile.id == cfg.selected_profile_id)
}

pub(super) fn setup_panel_style(theme: &ThemeConfig) -> String {
    format!(
        "padding:14px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:12px;",
        theme.border, theme.panel_background
    )
}

pub(super) fn input_style(theme: &ThemeConfig) -> String {
    format!(
        "width:100%; padding:10px 12px; border-radius:10px; border:1px solid {}; background:{}; color:{};",
        theme.border, theme.panel_background_alt, theme.text_primary
    )
}

pub(super) fn apply_button_style(theme: &ThemeConfig, enabled: bool) -> String {
    let opacity = if enabled { "1.0" } else { "0.55" };
    let cursor = if enabled { "pointer" } else { "not-allowed" };
    format!(
        "padding:10px 14px; border-radius:10px; border:1px solid {}; background:{}; color:{}; font-weight:700; cursor:{}; opacity:{};",
        theme.button_border, theme.button_background, theme.button_text, cursor, opacity
    )
}

#[component]
pub(in crate::telemetry_dashboard) fn NetworkUtcControls() -> Element {
    let requests = super::super::station_settings_request::use_factory();
    let mut utc = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let status = auth::current_status();
    if !status.permissions.set_system_time {
        return rsx! {};
    }
    let recovery = status.station_role.as_deref() == Some("rrls");
    rsx! {
        fieldset {
            legend { "Network UTC time" }
            if recovery {
                super::super::gse_panel::InfoNote {summary:"Applied by the primary",paragraphs:vec!["The primary validates and applies this network UTC request; the RRLS machine clock is unchanged.".into()]}
            }
            div {
                label {
                    "UTC date and time "
                    input { r#type: "datetime-local", value: "{utc}", step: "1",
                        oninput: move |event| utc.set(event.value()) }
                }
                button { disabled: busy() || (recovery && !super::super::COMMAND_PROXY_STATUS.read().as_ref().is_some_and(|s|s.available)), onclick: move |_| {
                    let utc_ms = match super::super::recording_download::input_utc_ms(&utc()) {
                        Ok(value) => value,
                        Err(error) => { message.set(error); return; }
                    };
                    let request = requests.post::<_, serde_json::Value>(
                        "/api/network_time", &serde_json::json!({"source":"client","utc_ms":utc_ms})
                    );
                    busy.set(true);
                    spawn(async move {
                        let result = request.await;
                        if !requests.current() { return; }
                        message.set(match result {
                            Ok(value) if recovery => primary_utc_proxy_response(value),
                            Ok(_) => "Network UTC source updated.".into(),
                            Err(error) => format!("Network UTC was not updated: {error}"),
                        });
                        busy.set(false);
                    });
                }, "Set network UTC" }
                button { disabled: busy() || (recovery && !super::super::COMMAND_PROXY_STATUS.read().as_ref().is_some_and(|s|s.available)), onclick: move |_| {
                    let utc_ms = super::super::current_wallclock_ms();
                    let request = requests.post::<_, serde_json::Value>(
                        "/api/network_time", &serde_json::json!({"source":"client","utc_ms":utc_ms})
                    );
                    busy.set(true);
                    spawn(async move {
                        let result = request.await;
                        if !requests.current() { return; }
                        message.set(match result {
                            Ok(value) if recovery => primary_utc_proxy_response(value),
                            Ok(_) => "Network UTC source updated.".into(),
                            Err(error) => format!("Network UTC was not updated: {error}"),
                        });
                        busy.set(false);
                    });
                }, "Use client time" }
                super::super::disabled_reason::DisabledReason {
                    subject: "Network UTC".to_string(),
                    reason: network_utc_reason(recovery, super::super::COMMAND_PROXY_STATUS.read().as_ref()),
                    control: "network-utc".to_string(),
                }
                super::super::gse_panel::InfoNote {summary:"About network UTC",paragraphs:vec!["Sets the station's network UTC source. A correction over 1 s steps the network clock at once while steps are allowed (Startup/Idle); smaller ones, and any from Armed through Recovery, slew at 20 ppm. The server system clock is unchanged.".into()]}
            }
            p { role: "status", "{message}" }
        }
    }
}

/// Why the RRLS cannot set network UTC: the primary applies it through the
/// command relay, which must be available.
pub(super) fn network_utc_reason(
    recovery: bool,
    proxy: Option<&auth::CommandProxyStatus>,
) -> Option<String> {
    if !recovery || proxy.is_some_and(|status| status.available) {
        return None;
    }
    Some(
        proxy
            .map(|status| status.reason.trim())
            .filter(|reason| !reason.is_empty())
            .map(|reason| format!("Primary GS link not ready: {reason}"))
            .unwrap_or_else(|| "Primary GS link not ready".into()),
    )
}

pub(super) fn request_gate_diagnostics(status: &serde_json::Value, recovery: bool) -> String {
    let scope = if recovery {
        "RRLS local backend"
    } else {
        "Backend gate"
    };
    let Some(gate) = status.get("request_gate") else {
        return format!("{scope}: request-gate diagnostics unavailable.");
    };
    let mode = match gate["hitl_mode"].as_bool() {
        Some(true) => "HITL",
        Some(false) => "non-HITL",
        None => "unknown",
    };
    format!(
        "{scope}: mode={mode} · detailed state={} · prelaunch={} · valve interlock={} · {} · {}",
        gate["flight_state"].as_str().unwrap_or("unknown"),
        gate["prelaunch"]
            .as_bool()
            .map(|value| if value { "yes" } else { "no" })
            .unwrap_or("unknown"),
        gate["button_interlock_satisfied"]
            .as_bool()
            .map(|value| if value { "satisfied" } else { "blocked" })
            .unwrap_or("unknown"),
        status["message"]
            .as_str()
            .unwrap_or("No local sequence status"),
        status["configuration_error"]
            .as_str()
            .unwrap_or("Pressure configuration valid"),
    )
}

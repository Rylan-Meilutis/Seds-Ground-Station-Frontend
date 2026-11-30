//! HTTP replies, layout commands, query decoding and the state frame wire format.
use super::*;

pub(super) fn reply(status: u16, body: Vec<u8>, content_type: &str) -> Reply {
    Reply {
        status,
        body,
        content_type: content_type.into(),
    }
}

pub(super) fn json_reply(value: &Value) -> Reply {
    reply(
        200,
        serde_json::to_vec(value).unwrap_or_default(),
        "application/json",
    )
}

pub(super) fn text_reply(status: u16, text: &str) -> Reply {
    reply(
        status,
        text.as_bytes().to_vec(),
        "text/plain; charset=utf-8",
    )
}

/// Every command name the layout can send (`cmd` fields and widget `actions` lists).
pub(super) fn layout_commands(layout: &Value, out: &mut Vec<String>) {
    match layout {
        Value::Object(map) => {
            for (key, value) in map {
                match (key.as_str(), value) {
                    ("cmd" | "action_cmd", Value::String(cmd)) if !out.contains(cmd) => {
                        out.push(cmd.clone())
                    }
                    ("actions", Value::Array(items)) => {
                        for item in items {
                            if let Value::String(cmd) = item
                                && !out.contains(cmd)
                            {
                                out.push(cmd.clone());
                            }
                        }
                        layout_commands(value, out);
                    }
                    _ => layout_commands(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| layout_commands(item, out)),
        _ => {}
    }
}

pub(super) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encodes one path segment as the dashboard does.
pub(crate) fn percent_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A recorded or scenario state as the station's network contract states it:
/// `FlightState` (network state, fill sub-phase, FC phase) and the matching
/// `MissionPhase` (the operator phase the dashboard's views follow). Older
/// recordings carry the retired detailed names; the station reports those as
/// their network state with the name as detail.
pub(super) fn state_wire(
    name: &str,
    previous: Option<&'static str>,
    mode: super::super::Mode,
    since_ms: i64,
) -> (Value, Value, &'static str) {
    const FC: [(&str, u8); 6] = [
        ("Ascent", 8),
        ("Coast", 9),
        ("Apogee", 10),
        ("Descent", 11),
        ("Reefing", 12),
        ("ParachuteDeploy", 11),
    ];
    let fill_label = |n: &str| match n {
        "PreFill" => Some("Pre-fill"),
        "FillTest" => Some("Fill test"),
        "NitrogenFill" => Some("Nitrogen fill"),
        "NitrousFill" => Some("Nitrous fill"),
        _ => None,
    };
    let (network, fill, fc) = if let Some(label) = fill_label(name) {
        ("Fill", Some((name, label)), None)
    } else if let Some((label, value)) = FC.iter().find(|(n, _)| *n == name) {
        (
            "InFlight",
            None,
            Some(
                json!({"value": value, "label": if *label == "ParachuteDeploy" { "Descent" } else { label }, "source": "fc_state_report", "age_ms": 0}),
            ),
        )
    } else {
        (
            match name {
                "Startup" | "Unknown" => "Startup",
                "Idle" => "Idle",
                "Fill" => "Fill",
                "Armed" => "Armed",
                "Launch" => "Launch",
                "InFlight" => "InFlight",
                "Landed" | "Recovery" => "Landed",
                "Aborted" => "Aborted",
                _ => "Idle",
            },
            None,
            None,
        )
    };
    let phase: &'static str = match network {
        "Startup" => "startup",
        "Idle" => "idle",
        "Fill" | "Armed" => "fill",
        "Launch" => "launch",
        "InFlight" => "in_flight",
        "Landed" => "landed",
        _ => match previous {
            Some(p @ ("in_flight" | "landed")) => p,
            _ => "idle",
        },
    };
    let phase_label = match phase {
        "startup" => "Startup",
        "idle" => "Idle",
        "fill" => "Fill",
        "launch" => "Launch",
        "in_flight" => "In flight",
        _ => "Landed",
    };
    let detail = fill.map(|(_, label)| label.to_string()).or_else(|| {
        fc.as_ref()
            .and_then(|f| f["label"].as_str().map(str::to_owned))
    });
    let state_label = match network {
        "InFlight" => "In flight",
        "Armed" => "Armed",
        "Aborted" => "Aborted",
        _ => phase_label,
    };
    let flight_state = json!({"state": network, "label": state_label, "fill_phase": fill.map(|(n, _)| n), "fill_phase_label": fill.map(|(_, l)| l), "fc_phase": fc});
    let player_mode = match mode {
        super::super::Mode::TestFire => "test_fire",
        super::super::Mode::Hitl => "hitl",
        _ => "flight",
    };
    let mission = json!({
        "phase": phase, "label": phase_label, "detail": detail, "detailed": network,
        "fill_phase": fill.map(|(n, _)| n), "fill_phase_label": fill.map(|(_, l)| l), "fc_phase": fc,
        "mode": player_mode, "manual_only": false, "aborted": network == "Aborted", "required_boards_seen": true,
        "fill_activity": fill.is_some(), "disconnect_aborts_armed": false, "comms_loss_landed": false, "since_ms": since_ms,
        "simulated": mode == super::super::Mode::GroundTest && matches!(phase, "in_flight" | "landed"),
    });
    (flight_state, mission, phase)
}

/// Station settings a replay bundle snapshots (GroundStation26
/// `recording_bundle_settings`); a session without them says so.
pub(crate) const STATION_SETTINGS: [&str; 9] = [
    "/api/fill_targets",
    "/api/flight_setup",
    "/api/auto_zero",
    "/api/calibration/kg50_input",
    "/api/gse/config",
    "/api/fc/launch-site",
    "/api/safety/about",
    "/api/apogee_planner",
    "/api/station/parameters",
];

/// Routes that only a live station can answer, with what the panel says.
/// Writes are answered separately (acknowledged or refused, never sent).
pub(crate) fn live_only(path: &str) -> Option<&'static str> {
    let starts = |prefix: &str| path.starts_with(prefix);
    Some(match path {
        "/api/live_streams" => "Live cameras need a Ground Station.",
        _ if starts("/api/media-assets") || starts("/api/video/") => {
            "Live video needs a Ground Station."
        }
        _ if starts("/api/stream/raw") => {
            "The raw packet feed is live only; it needs a Ground Station."
        }
        "/api/antenna/status" => "Antenna tracking is live only; it needs a Ground Station.",
        _ if starts("/api/rrls/") => "The RRLS relay link is live only; it needs a Ground Station.",
        _ if starts("/api/radio/") => "Radio checks are live only; they need a Ground Station.",
        _ if starts("/api/board-recovery/") || starts("/api/board_abort") => {
            "Board recovery is live only; it needs a Ground Station."
        }
        _ if starts("/api/recovery") => {
            "Recovery tracking is live only; it needs a Ground Station."
        }
        _ if starts("/api/proximity") => {
            "The proximity lock is live only; it needs a Ground Station."
        }
        _ if starts("/api/igt") => "The integrated ground test runs on a Ground Station.",
        "/api/gse/status" => "GSE sequences run on a Ground Station.",
        _ if starts("/api/actuator/") => "Actuator status is live only; it needs a Ground Station.",
        _ if starts("/api/firmware-sim") => "Firmware simulation runs on a Ground Station.",
        _ if starts("/api/firmware/") => "Flashing needs a station.",
        _ if starts("/api/checklists/sync") => "Checklist sync needs a Ground Station.",
        _ if starts("/api/sd_download") => "Board SD downloads need a Ground Station.",
        _ if starts("/api/daq/dac") => "The DAQ signal generator needs a Ground Station.",
        _ if starts("/api/mission-settings") => {
            "Shared settings sync between stations is live only; it needs a Ground Station."
        }
        _ if starts("/api/admin/") || starts("/api/stream-roles") => {
            "User and access management needs a Ground Station."
        }
        _ if starts("/api/station/pairing") => "Station pairing needs a Ground Station.",
        _ if starts("/api/system/power") => "Station power control needs a Ground Station.",
        _ if starts("/api/watch/") || starts("/api/auth/watch-token") => {
            "The watch companion pairs with a Ground Station."
        }
        _ => return None,
    })
}

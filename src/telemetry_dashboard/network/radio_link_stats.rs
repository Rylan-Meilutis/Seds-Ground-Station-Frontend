//! Radio link statistics served by the backend (`GET /api/radio/link_stats`):
//! the station's own counters, always on, and the radio modem's counters,
//! read on request. Every label and number comes from the backend; this view
//! only arranges them.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct HostDelta {
    #[serde(default)]
    pub span_ms: u64,
    #[serde(default)]
    pub good_frames: u64,
    #[serde(default)]
    pub crc_failures: u64,
    #[serde(default)]
    pub crc_failure_percent: Option<f64>,
    #[serde(default)]
    pub radio_rx_packets: Option<u64>,
    #[serde(default)]
    pub radio_tx_packets: Option<u64>,
    #[serde(default)]
    pub radio_tx_retries: Option<u64>,
    #[serde(default)]
    pub retry_percent: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct ModemCounters {
    #[serde(default)]
    pub local_rssi: Option<u32>,
    #[serde(default)]
    pub local_noise: Option<u32>,
    #[serde(default)]
    pub packets_since_report: Option<u64>,
    #[serde(default)]
    pub rx_errors: Option<u64>,
    #[serde(default)]
    pub corrected_packets: Option<u64>,
    #[serde(default)]
    pub tx_errors: Option<u64>,
    #[serde(default)]
    pub serial_rx_overflow: Option<u64>,
    #[serde(default)]
    pub temperature_c: Option<i64>,
    #[serde(default)]
    pub other: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct Signal {
    #[serde(default)]
    pub margin: Option<i64>,
    #[serde(default)]
    pub margin_db_sik_scale: Option<f64>,
    #[serde(default)]
    pub rssi_dbm_sik_scale: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct DamagedVsLost {
    #[serde(default)]
    pub air_received: Option<u64>,
    #[serde(default)]
    pub air_damaged_dropped: Option<u64>,
    #[serde(default)]
    pub air_corrected: Option<u64>,
    #[serde(default)]
    pub host_frames_good: u64,
    #[serde(default)]
    pub host_damaged: u64,
    #[serde(default)]
    pub reliable_retries: Option<u64>,
    #[serde(default)]
    pub damaged_percent: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct ModemRead {
    #[serde(default)]
    pub unix_ms: u64,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub identity: Option<String>,
    #[serde(default)]
    pub counters: Option<ModemCounters>,
    #[serde(default)]
    pub signal: Option<Signal>,
    #[serde(default)]
    pub damaged_vs_lost: Option<DamagedVsLost>,
    #[serde(default)]
    pub raw: Vec<String>,
    #[serde(default)]
    pub radio_hold_ms: u64,
    #[serde(default)]
    pub data_mode: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct LinkStatsStatus {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub read_allowed: bool,
    #[serde(default)]
    pub blocked_reason: Option<String>,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub poll_period_s: Option<u64>,
    #[serde(default)]
    pub last_read: Option<ModemRead>,
    #[serde(default)]
    pub reads: Vec<ModemRead>,
    #[serde(default)]
    pub host_last_5_min: Option<HostDelta>,
}

#[derive(Deserialize)]
struct ReadReply {
    accepted: bool,
    #[serde(default)]
    reason: Option<String>,
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "–".to_string(), |v| v.to_string())
}

fn pct(v: Option<f64>) -> String {
    v.map_or_else(String::new, |v| format!(" ({v:.1}%)"))
}

/// "Station (last 5 min): 430 good frames, 3 CRC failures (0.7%) · radio
/// side 600 received, 200 sent, 6 retried (3.0%)".
pub(in crate::telemetry_dashboard) fn host_line(h: &HostDelta) -> String {
    let mut line = format!(
        "Station (last {} min): {} good frames, {} CRC failures{}",
        (h.span_ms / 60_000).max(1),
        h.good_frames,
        h.crc_failures,
        pct(h.crc_failure_percent)
    );
    if let (Some(rx), Some(tx), Some(retries)) =
        (h.radio_rx_packets, h.radio_tx_packets, h.radio_tx_retries)
    {
        line.push_str(&format!(
            " · radio side {rx} received, {tx} sent, {retries} retried{}",
            pct(h.retry_percent)
        ));
    }
    line
}

/// What "Read modem statistics" does, behind the section's (i).
const READ_INFO: &str = "Read modem statistics pauses the radio for about 3 s to read the modem's own counters (ATI7). Only in Startup or Idle; an Abort cancels it at once.";

pub(in crate::telemetry_dashboard) fn outcome_label(read: &ModemRead) -> &'static str {
    match read.outcome.as_str() {
        "read" => "Modem statistics read",
        "unparsed" => "Modem answered with no counters this station reads",
        "no_response" => "Modem did not answer",
        "cancelled" => "Read cancelled; the radio was given back",
        _ => "Read failed",
    }
}

/// "RSSI 182 (−31.2 dBm, SiK scale) · noise 41 · margin 141 (74.2 dB)".
pub(in crate::telemetry_dashboard) fn signal_line(read: &ModemRead) -> Option<String> {
    let c = read.counters.as_ref()?;
    let s = read.signal.clone().unwrap_or_default();
    let dbm = s
        .rssi_dbm_sik_scale
        .map_or_else(String::new, |v| format!(" ({v:.1} dBm, SiK scale)"));
    let db = s
        .margin_db_sik_scale
        .map_or_else(String::new, |v| format!(" ({v:.1} dB)"));
    Some(format!(
        "RSSI {}{dbm} · noise {} · margin {}{db}",
        opt(c.local_rssi),
        opt(c.local_noise),
        opt(s.margin)
    ))
}

/// Since the previous read: what the modem dropped as damaged, what ECC
/// repaired, what failed the station's CRC, and the reliable retries.
pub(in crate::telemetry_dashboard) fn damaged_line(d: &DamagedVsLost) -> String {
    format!(
        "Since the previous read: modem received {}, dropped {} damaged, repaired {} · station took {} frames, rejected {} by CRC · {} reliable retries · damaged {}",
        opt(d.air_received),
        opt(d.air_damaged_dropped),
        opt(d.air_corrected),
        d.host_frames_good,
        d.host_damaged,
        opt(d.reliable_retries),
        d.damaged_percent
            .map_or_else(|| "–".to_string(), |v| format!("{v:.1}%"))
    )
}

/// One line per earlier read: time, outcome and signal.
pub(in crate::telemetry_dashboard) fn earlier_line(read: &ModemRead) -> String {
    let mut line = format!("{} · {}", time(read.unix_ms), outcome_label(read));
    if let Some(signal) = signal_line(read) {
        line.push_str(" · ");
        line.push_str(&signal);
    }
    line
}

fn raw_text(read: &ModemRead) -> String {
    read.raw.join("\n")
}

fn time(ms: u64) -> String {
    crate::telemetry_dashboard::dashboard_messages::format_network_time(ms as i64)
}

#[component]
pub fn RadioLinkStats(ws_connected: bool, theme: ThemeConfig) -> Element {
    let mut status = use_signal(LinkStatsStatus::default);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    use_future(move || async move {
        loop {
            // Older backends have no such route: the section stays hidden.
            if let Ok(next) = super::http_get_json::<LinkStatsStatus>("/api/radio/link_stats").await
            {
                status.set(next);
            }
            super::status_push::wait("/api/radio/link_stats", 2000).await;
        }
    });
    let state = status.read().clone();
    if !state.available {
        return rsx! {};
    }
    let allowed = ws_connected
        && state.read_allowed
        && !state.running
        && !busy()
        && crate::auth::can_send_command("RadioModemCheck");
    let request = move |_| {
        if busy() {
            return;
        }
        let owner = match super::recording_download::ExportOwner::capture_ordinary_selected(|| true)
        {
            Ok(owner) => owner,
            Err(error) => {
                message.set(error);
                return;
            }
        };
        let call = super::station_settings_request::post_captured::<_, ReadReply>(
            "/api/radio/link_stats/read",
            &serde_json::json!({}),
            Ok(owner.clone()),
        );
        busy.set(true);
        message.set("Requesting a modem statistics read; the radio pauses for about 3 s.".into());
        spawn(async move {
            let result = call.await;
            if !owner.is_current() {
                return;
            }
            match result {
                Ok(reply) if reply.accepted => message.set("Modem statistics read started.".into()),
                Ok(reply) => message.set(format!(
                    "Modem statistics read was not accepted{}",
                    reply
                        .reason
                        .map_or_else(|| ".".into(), |r| format!(": {r}."))
                )),
                Err(error) => message.set(error),
            }
            busy.set(false);
        });
    };
    rsx! {
        section { class: "gs26-radio-link-stats",
            style: "padding:16px; margin-bottom:12px; border:1px solid {theme.border_soft}; border-radius:12px; min-width:0; color:{theme.text_primary}; background:{theme.panel_background}; overflow-wrap:anywhere;",
            crate::telemetry_dashboard::settings::info_modal::InfoHeading {
                title: "Radio link statistics".to_string(),
                info: match state.poll_period_s {
                    Some(period) => format!("{READ_INFO}\n\nThe station also reads the modem every {period} s while idle."),
                    None => READ_INFO.to_string(),
                },
            }
            if let Some(host) = &state.host_last_5_min {
                p { style: "margin:8px 0 4px;", "{host_line(host)}" }
            }
            if state.running {
                p { role: "status", style: "margin:4px 0;", strong { "The radio is paused for a modem read or check…" } }
            }
            if let Some(read) = &state.last_read {
                p { role: "status", style: "margin:8px 0 4px;",
                    strong { "{outcome_label(read)}" }
                    " · {time(read.unix_ms)} · {read.trigger} · radio paused {read.radio_hold_ms} ms"
                }
                p { style: "margin:4px 0; color:{theme.text_secondary};", "{read.summary}" }
                if let Some(identity) = &read.identity {
                    p { style: "margin:4px 0; color:{theme.text_secondary};", "Firmware: {identity}" }
                }
                if let Some(line) = signal_line(read) {
                    p { style: "margin:4px 0;", "{line}" }
                }
                if let Some(d) = &read.damaged_vs_lost {
                    p { style: "margin:4px 0;", "{damaged_line(d)}" }
                }
                if !read.raw.is_empty() {
                    crate::telemetry_dashboard::RememberedDetails { section_id: "network.radio_link.modem_answer", style: "margin:4px 0;", summary: rsx! { "Modem answer" },
                        pre { style: "white-space:pre-wrap; font-size:0.85rem; margin:4px 0;", "{raw_text(read)}" }
                    }
                }
            } else if state.blocked_reason.is_none() {
                p { class: "gs-empty", style: "margin:8px 0 4px;", "Modem counters not read yet." }
            }
            if state.reads.len() > 1 {
                crate::telemetry_dashboard::RememberedDetails { section_id: "network.radio_link.earlier_reads", style: "margin:4px 0;", summary: rsx! { "Earlier reads" },
                    ul { style: "margin:4px 0; padding-left:18px;",
                        for read in state.reads.iter().skip(1).take(10) {
                            li { "{earlier_line(read)}" }
                        }
                    }
                }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap; margin-top:8px;",
                button { r#type: "button", style: "min-height:44px;", disabled: !allowed,
                    title: READ_INFO,
                    onclick: request, "Read modem statistics" }
                if let Some(reason) = &state.blocked_reason {
                    span { class: "gs-disabled-reason", "Unavailable: {reason}." }
                }
            }
            if !message.read().is_empty() { p { role: "status", style: "margin:8px 0 0;", "{message}" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"available":true,"read_allowed":true,"blocked_reason":null,"running":false,
        "poll_period_s":null,"host_period_ms":10000,
        "last_read":{"unix_ms":1700000060000,"trigger":"operator","outcome":"read",
          "summary":"modem link statistics read","identity":"RFD ASYNC 4.03 on RFD900X2",
          "counters":{"local_rssi":182,"local_noise":41,"packets_since_report":412,"rx_errors":9,"other":{}},
          "signal":{"margin":141,"margin_db_sik_scale":74.2,"rssi_dbm_sik_scale":-31.2},
          "damaged_vs_lost":{"air_received":412,"air_damaged_dropped":5,"air_corrected":0,
            "host_frames_good":430,"host_damaged":3,"reliable_retries":6,"damaged_percent":0.9},
          "raw":["L/R RSSI: 182/0"],"radio_hold_ms":2950,"data_mode":"resumed"},
        "reads":[],
        "host_last_5_min":{"span_ms":300000,"good_frames":430,"crc_failures":3,"crc_failure_percent":0.7,
          "radio_rx_packets":600,"radio_tx_packets":200,"radio_tx_retries":6,"retry_percent":3.0}}"#;

    #[test]
    fn backend_status_is_shown_as_served() {
        let status: LinkStatsStatus = serde_json::from_str(SAMPLE).unwrap();
        assert!(status.available && status.read_allowed);
        assert_eq!(
            host_line(status.host_last_5_min.as_ref().unwrap()),
            "Station (last 5 min): 430 good frames, 3 CRC failures (0.7%) · radio side 600 received, 200 sent, 6 retried (3.0%)"
        );
        let read = status.last_read.as_ref().unwrap();
        assert_eq!(outcome_label(read), "Modem statistics read");
        assert_eq!(
            signal_line(read).unwrap(),
            "RSSI 182 (-31.2 dBm, SiK scale) · noise 41 · margin 141 (74.2 dB)"
        );
        let line = damaged_line(read.damaged_vs_lost.as_ref().unwrap());
        assert!(line.contains("dropped 5 damaged"), "{line}");
        assert!(line.contains("rejected 3 by CRC"), "{line}");
        assert!(line.contains("6 reliable retries"), "{line}");
        assert!(line.ends_with("damaged 0.9%"), "{line}");
    }

    #[test]
    fn unknown_outcomes_are_failures_and_missing_counters_have_no_signal_line() {
        let read = ModemRead {
            outcome: "something_new".into(),
            ..Default::default()
        };
        assert_eq!(outcome_label(&read), "Read failed");
        assert!(signal_line(&read).is_none());
    }

    #[test]
    fn empty_object_from_an_old_server_hides_the_section() {
        let status: LinkStatsStatus = serde_json::from_str("{}").unwrap();
        assert!(!status.available);
    }
}

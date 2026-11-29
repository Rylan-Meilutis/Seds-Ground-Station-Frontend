use dioxus::prelude::*;
use serde::Deserialize;
#[derive(Clone, Default, Deserialize)]
struct Status {
    enabled: bool,
    role: Option<String>,
    forwarding: bool,
    #[serde(default)]
    relay_requested: bool,
}
#[component]
pub(in crate::telemetry_dashboard) fn RecoveryStatus() -> Element {
    let mut status = use_signal(Status::default);
    use_future(move || async move {
        loop {
            if let Ok(next) = super::http_get_json::<Status>("/api/rrls/status").await {
                status.set(next);
            }
            super::status_push::wait("/api/rrls/status", 1000).await;
        }
    });
    let state = status.read();
    if !state.enabled {
        return rsx! {};
    }
    let label = match (state.role.as_deref(), state.forwarding) {
        (Some("rrls"), true) => "RRLS · recovery relay active · local controls read-only",
        (Some("rrls"), false) => "RRLS · receiving AV-bay data · local controls read-only",
        (_, true) => "GroundStation · recovery relay path",
        _ if state.relay_requested => "GroundStation · waiting for recovery relay readiness",
        _ => "GroundStation · direct AV-bay path",
    };
    rsx! {div {class:"gs26-recovery-status",role:"status",style:"flex:0 0 auto;font-size:var(--gs-text-xs);", "{label}"}}
}

#[cfg(test)]
mod backend_contract_tests {
    use super::Status;
    #[test]
    fn rrls_status_decodes_for_a_station_and_a_relaying_rrls() {
        let idle: Status = crate::backend_contract::decode("rrls/status");
        assert!(!idle.enabled && idle.role.is_none() && !idle.forwarding && !idle.relay_requested);
        let relaying: Status = crate::backend_contract::decode("rrls/status-relaying");
        assert!(relaying.enabled && relaying.forwarding && relaying.relay_requested);
        assert_eq!(relaying.role.as_deref(), Some("rrls"));
    }
}

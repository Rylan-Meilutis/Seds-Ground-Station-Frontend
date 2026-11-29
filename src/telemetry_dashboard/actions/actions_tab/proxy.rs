//! Primary-proxy messages and UTC proxy responses.
use super::*;

pub(super) fn primary_proxy_message(status: Option<&auth::CommandProxyStatus>) -> String {
    let Some(status) = status else {
        return "Primary command control is unavailable. This RRLS cannot take standalone hardware authority.".into();
    };
    if let Some(request) = &status.pending {
        return format!(
            "{}: queued at RRLS; waiting for the primary. Device state is unconfirmed.",
            request.operation
        );
    }
    if let Some(request) = &status.last {
        return match request.phase.as_str() {
            "accepted_by_primary" if request.primary_accepted => format!(
                "{}: accepted by the primary. Await fresh board telemetry for device confirmation.",
                request.operation
            ),
            "rejected_by_primary" | "denied" => format!(
                "{}: rejected. {}",
                request.operation,
                request
                    .error
                    .as_deref()
                    .unwrap_or("The primary did not accept this request.")
            ),
            _ => format!(
                "{}: outcome unknown. Check board telemetry before retrying. {}",
                request.operation,
                request.error.as_deref().unwrap_or("")
            ),
        };
    }
    if !status.available {
        return format!("Primary command control unavailable: {}", status.reason);
    }
    "Commands are sent through the primary ground station. Button illumination follows fresh board reports.".into()
}

#[cfg(test)]
mod primary_proxy_tests {
    use super::*;
    #[test]
    fn admission_and_primary_acceptance_never_claim_device_confirmation() {
        let request = auth::CommandProxyRequest {
            request_id: "one".into(),
            operation: "Nitrogen".into(),
            phase: "pending_primary".into(),
            ..Default::default()
        };
        let mut status = auth::CommandProxyStatus {
            pending: Some(request.clone()),
            ..Default::default()
        };
        assert!(primary_proxy_message(Some(&status)).contains("waiting for the primary"));
        status.pending = None;
        status.last = Some(auth::CommandProxyRequest {
            phase: "accepted_by_primary".into(),
            primary_accepted: true,
            device_confirmed: true,
            ..request
        });
        let message = primary_proxy_message(Some(&status));
        assert!(message.contains("Await fresh board telemetry"));
        assert!(!message.contains("device confirmed"));
        status.last.as_mut().unwrap().phase = "denied".into();
        assert!(primary_proxy_message(Some(&status)).contains("rejected"));
        status.last.as_mut().unwrap().phase = "unknown".into();
        assert!(primary_proxy_message(Some(&status)).contains("outcome unknown"));
        assert!(primary_proxy_message(None).contains("cannot take standalone"));
        assert!(
            primary_utc_proxy_response(serde_json::json!({"network_utc_ms":1}))
                .contains("admission is unknown")
        );
    }
}

pub(super) fn primary_utc_proxy_response(value: serde_json::Value) -> String {
    let Ok(status) = serde_json::from_value::<auth::CommandProxyStatus>(value) else {
        return "Network UTC admission is unknown; the RRLS returned an unsupported response."
            .into();
    };
    let queued = status.supported
        && status.pending.as_ref().is_some_and(|request| {
            request.operation == "NetworkUtc"
                && request.phase == "pending_primary"
                && !request.primary_accepted
        });
    if !queued {
        return "Network UTC admission is unknown; check primary status before retrying.".into();
    }
    // The host-scoped poll publishes live status; this response only describes admission.
    "Network UTC request queued at RRLS; waiting for primary acceptance.".into()
}

#[cfg(test)]
mod cosmetic_request_truth_tests {
    use super::*;
    #[test]
    fn cosmetic_desire_and_local_send_never_illuminate_as_physical_feedback() {
        for cmd in ["ToggleAvBayUnderglow", "ToggleFlightBuzzer"] {
            for observed in [None, Some(false), Some(true)] {
                for sent in [false, true] {
                    assert_eq!(merge_command_feedback(cmd, observed, sent), None);
                }
            }
            assert_eq!(
                cosmetic_requested(cmd, Some(false), Some(true)),
                Some(false)
            );
            assert_eq!(cosmetic_requested(cmd, None, Some(true)), Some(true));
            // Legacy desired-as-actuated is not network feedback.
            assert_eq!(cosmetic_confirmed(cmd, None, Some(true)), None);
            // Only a network value equal to the request is shown.
            assert_eq!(cosmetic_confirmed(cmd, Some(false), None), None);
            assert_eq!(cosmetic_confirmed(cmd, Some(false), Some(true)), None);
            assert_eq!(
                cosmetic_confirmed(cmd, Some(false), Some(false)),
                Some(false)
            );
        }
        assert_eq!(
            cosmetic_confirmed("NitrogenClose", Some(true), Some(true)),
            None
        );
        assert_eq!(
            merge_command_feedback("NitrogenClose", Some(false), true),
            Some(false)
        );
        assert_eq!(merge_command_feedback("NitrogenClose", None, true), None);
    }
}

#[cfg(test)]
mod disabled_reason_tests {
    use super::*;
    #[test]
    fn unavailable_controls_show_only_the_backend_reason_without_new_gating() {
        let mut control: super::super::super::ActionControl = serde_json::from_value(serde_json::json!({
            "cmd":"Nitrogen","enabled":false,"blink":"none","actuated":null,
            "disabled_reason":"Fill-system manual control is unavailable while the launch sequence is active."
        })).unwrap();
        assert_eq!(
            backend_disabled_reason(&control),
            control.disabled_reason.as_deref()
        );
        control.enabled = true;
        assert!(backend_disabled_reason(&control).is_none());
        control.enabled = false;
        control.disabled_reason = None;
        assert!(backend_disabled_reason(&control).is_none());
    }
}

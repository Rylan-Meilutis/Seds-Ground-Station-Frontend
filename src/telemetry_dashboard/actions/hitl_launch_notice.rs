//! HITL: a Launch was sent and Reset all boards has not completed since
//! (GroundStation action policy `hitl_launch_reset`, to-do 413). The boards
//! may still be in the launch state. The notice shows the station's text while
//! the station reports it, and again as an alert when one of its commands (the
//! manual valves, and the fill and dump test's Start and Open Dump and Vent)
//! was just sent. The list is the station's (`commands`); the app keeps none.
//!
//! A warning only: it never holds, refuses, delays or changes a command. The
//! press is recorded after the command went out (`note_sent`): on the WebSocket
//! route after the frame was sent, on the RRLS route after the RRLS admitted the
//! primary request (HTTP 202).
use super::layout::ThemeConfig;
use super::{ActionPolicyMsg, HitlLaunchResetWarning};
use dioxus::prelude::*;

/// The last warned press: (command, the warning's `launch_seen_utc_ms`).
static PRESSED: GlobalSignal<Option<(String, i64)>> = Signal::global(|| None);

/// The press to warn about, if `cmd` is one of the warning's commands.
pub(super) fn warned_press(policy: &ActionPolicyMsg, cmd: &str) -> Option<(String, i64)> {
    let warning = policy.hitl_launch_reset.as_ref()?;
    warning
        .commands
        .iter()
        .any(|listed| listed == cmd)
        .then(|| (cmd.to_owned(), warning.launch_seen_utc_ms))
}

/// Called after a command was sent; only records it for the notice.
pub(in crate::telemetry_dashboard) fn note_sent(policy: &ActionPolicyMsg, cmd: &str) {
    if let Some(press) = warned_press(policy, cmd) {
        *PRESSED.write() = Some(press);
    }
}

/// The alert line for a press that belongs to the current warning.
pub(super) fn press_text(
    warning: &HitlLaunchResetWarning,
    pressed: Option<&(String, i64)>,
) -> Option<String> {
    let (cmd, seen) = pressed?;
    (*seen == warning.launch_seen_utc_ms).then(|| {
        format!(
            "{cmd} was sent while the boards may still be in the launch state. Check that the valve really moved."
        )
    })
}

#[component]
pub(in crate::telemetry_dashboard) fn HitlLaunchResetNotice(
    action_policy: Signal<ActionPolicyMsg>,
    theme: ThemeConfig,
) -> Element {
    let Some(warning) = action_policy.read().hitl_launch_reset.clone() else {
        return rsx! {};
    };
    let pressed = PRESSED.read().clone();
    let alert = press_text(&warning, pressed.as_ref());
    rsx! {
        aside {
            role: "status",
            class: "gs26-connection-notice gs26-layout-notice",
            "data-testid": "hitl-launch-reset-notice",
            style: "border-color:{theme.warning_border};background:{theme.warning_background};color:{theme.warning_text};",
            div { class: "gs26-layout-notice-body",
                strong { "Boards may still be in the launch state" }
                p { "{warning.message}" }
                if let Some(text) = alert {
                    p { role: "alert", "data-testid": "hitl-launch-reset-press", strong { "{text}" } }
                }
            }
            if pressed.is_some() {
                div { class: "gs26-layout-notice-actions",
                    button {
                        onclick: move |_| *PRESSED.write() = None,
                        "Dismiss"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(warning: Option<serde_json::Value>) -> ActionPolicyMsg {
        let mut value = serde_json::json!({"key_enabled": true, "controls": []});
        if let Some(warning) = warning {
            value["hitl_launch_reset"] = warning;
        }
        serde_json::from_value(value).unwrap()
    }

    fn warning() -> serde_json::Value {
        serde_json::json!({
            "message": "Boards may still be launched.",
            "launch_seen_utc_ms": 42,
            "commands": ["Dump", "NormallyOpen", "Pilot", "Nitrogen", "NitrogenClose", "Nitrous", "NitrousClose", "StartFillDumpTest", "OpenDumpForTest"]
        })
    }

    #[test]
    fn the_station_warning_decodes_and_names_the_valve_presses() {
        let policy = policy(Some(warning()));
        let decoded = policy.hitl_launch_reset.clone().unwrap();
        assert_eq!(decoded.message, "Boards may still be launched.");
        assert_eq!(decoded.launch_seen_utc_ms, 42);
        for cmd in [
            "Dump",
            "NormallyOpen",
            "Pilot",
            "Nitrogen",
            "NitrousClose",
            "StartFillDumpTest",
            "OpenDumpForTest",
        ] {
            assert_eq!(warned_press(&policy, cmd), Some((cmd.to_owned(), 42)));
        }
        for cmd in [
            "Abort",
            "Launch",
            "StartFill",
            "ResetLaunchLatch",
            "EndFillDumpTest",
        ] {
            assert_eq!(warned_press(&policy, cmd), None, "{cmd}");
        }
    }

    #[test]
    fn the_list_is_the_stations_only() {
        // A station that lists only the manual valves (before to-do 697): the
        // fill and dump test presses raise no alert; the app adds nothing.
        let mut older = warning();
        older["commands"] = serde_json::json!(["Dump", "Nitrous"]);
        let policy = policy(Some(older));
        assert_eq!(warned_press(&policy, "StartFillDumpTest"), None);
        assert_eq!(warned_press(&policy, "OpenDumpForTest"), None);
        assert_eq!(
            warned_press(&policy, "Nitrous"),
            Some(("Nitrous".into(), 42))
        );
    }

    #[test]
    fn no_warning_from_an_older_or_quiet_station() {
        let policy = policy(None);
        assert!(policy.hitl_launch_reset.is_none());
        assert_eq!(warned_press(&policy, "Dump"), None);
    }

    #[test]
    fn the_alert_belongs_to_the_current_warning_only() {
        let decoded = policy(Some(warning())).hitl_launch_reset.unwrap();
        assert_eq!(press_text(&decoded, None), None);
        let text = press_text(&decoded, Some(&("Nitrous".into(), 42))).unwrap();
        assert!(text.starts_with("Nitrous was sent"), "{text}");
        // A press from an earlier warning (before a Reset all boards) is stale.
        assert_eq!(press_text(&decoded, Some(&("Nitrous".into(), 7))), None);
    }

    /// The success branch of a send route: from `start` up to the failure branch.
    fn success_branch<'a>(source: &'a str, start: &str, failure: &str) -> &'a str {
        let from = source.find(start).expect(start);
        let to = from + source[from..].find(failure).expect(failure);
        &source[from..to]
    }

    #[test]
    fn both_send_routes_record_the_press_only_after_the_send_was_accepted() {
        const NOTE: &str = "hitl_launch_notice::note_sent(&ACTION_POLICY_SIGNAL.peek(), ";
        // Direct: after the WebSocket frame went out.
        let direct = include_str!("../dashboard_component/commands.rs");
        let sent = success_branch(direct, "sender.send_owned(owner)", "Err(error) =>");
        assert!(sent.contains(&format!("{NOTE}cmd);")), "direct route");
        // RRLS: after the RRLS admitted the primary request (HTTP 202).
        let rrls = include_str!("../dashboard_component/status.rs");
        let admitted = success_branch(rrls, "post_primary(&owner).await", "Err(error) =>");
        assert!(
            admitted.contains(&format!("{NOTE}&command);")),
            "RRLS route"
        );
        // Each route records once, and never on the failure path.
        for source in [direct, rrls] {
            assert_eq!(source.matches(NOTE).count(), 1);
        }
    }
}

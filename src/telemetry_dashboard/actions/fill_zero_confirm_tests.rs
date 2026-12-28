//! The station's zero warning on Start fill (GroundStation26 `fill_zero`): the
//! StartFill control carries `confirm` {id "fill_zero_continue"} and the station
//! refuses the plain press. A press through the Actions buttons' own press
//! functions shows that dialog and sends nothing; Cancel sends nothing; the
//! dialog's button sends StartFill with the id.
use super::*;
use crate::telemetry_dashboard as dashboard;
use dashboard::command_owner::{ClickOrigin, isolated_test_child, legacy_test_dom};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const SOURCE: &str = "action:StartFill";

fn press() {
    dashboard::command_pointer_down(SOURCE, "StartFill", 1, true, true, false);
    dashboard::command_click_with_origin(SOURCE, "StartFill", ClickOrigin::Pointer, Some(1), false);
}
fn sent(rx: &mut UnboundedReceiver<dashboard::QueuedCommand>) -> Vec<(String, Option<String>)> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .map(|queued| {
            (
                queued.owner.command().to_owned(),
                queued.owner.confirmation().map(str::to_owned),
            )
        })
        .collect()
}
fn policy(confirm: serde_json::Value) {
    *dashboard::ACTION_POLICY_SIGNAL.write() = serde_json::from_value(serde_json::json!({
        "key_enabled": true, "software_buttons_enabled": true,
        "controls": [{"cmd": "StartFill", "enabled": true, "blink": "none", "actuated": null, "confirm": confirm}]
    }))
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn start_fill_shows_the_stations_zero_warning_and_sends_its_id_only_on_continue() {
    if !isolated_test_child(
        module_path!(),
        "start_fill_shows_the_stations_zero_warning_and_sends_its_id_only_on_continue",
    ) {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let (tx, mut rx) = unbounded_channel();
        *dashboard::WS_SENDER.write() = Some(dashboard::WsSender { tx });
        policy(serde_json::json!({"id": "fill_zero_continue", "title": "Zero not confirmed",
            "message": "The 50 kg cell was not zeroed for this fill.", "button": "Continue with this zero"}));

        press();
        assert_eq!(pending_command().as_deref(), Some("StartFill"), "the dialog shows");
        let ((title, _, button), id) = dialog("StartFill").unwrap();
        assert_eq!(
            (title.as_ref(), button.as_ref(), id.as_deref()),
            ("Zero not confirmed", "Continue with this zero", Some("fill_zero_continue"))
        );
        assert_eq!(sent(&mut rx), vec![], "nothing before the answer");
        cancel_pending();
        assert_eq!(pending_command(), None);
        assert_eq!(sent(&mut rx), vec![], "Cancel sends nothing");

        press();
        confirm_pending();
        assert_eq!(
            sent(&mut rx),
            vec![("StartFill".into(), Some("fill_zero_continue".into()))],
            "Continue sends StartFill once, with the station's id"
        );
    });
}

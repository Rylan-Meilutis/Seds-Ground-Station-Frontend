//! In-app confirmation works in native webviews without platform JavaScript dialogs.
use dioxus::prelude::*;

#[derive(Clone)]
struct PendingCommand {
    identity: std::sync::Arc<()>,
    command: String,
    message: Text,
    title: Text,
    confirm: Text,
    dispatch: fn(&str, super::CommandOwner),
    owner: super::CommandOwner,
    station: String,
    session: Option<String>,
    /// The station's confirmation id (action policy `confirm`), sent with
    /// the command once the operator confirms; None for the app's own or the
    /// layout's dialogs, which the station does not check.
    confirmation: Option<String>,
}
static PENDING: GlobalSignal<Option<PendingCommand>> = Signal::global(|| None);

// This is UI burst protection only, never a command/permission deadline. Keep
// just the former dialog hit area after consuming its command, so the second
// click cannot activate a different control newly exposed underneath. This
// bounds protection to the existing activation interval, not arbitrary OS
// double-click settings. The rest of the screen, including Stop, stays usable.
// The hit area is never drawn: the panel leaves the screen in the same frame
// as its backdrop (see `retired_style`), so dismissal looks instant.
#[derive(Clone)]
struct RetiredDialog {
    identity: std::sync::Arc<()>,
    message: Text,
    title: Text,
    confirm: Text,
    retired_ms: f64,
}
static RETIRED: GlobalSignal<Option<RetiredDialog>> = Signal::global(|| None);
fn retire_dialog(pending: &PendingCommand) {
    *RETIRED.write() = Some(RetiredDialog {
        identity: pending.identity.clone(),
        message: pending.message.clone(),
        title: pending.title.clone(),
        confirm: pending.confirm.clone(),
        retired_ms: super::monotonic_now_ms(),
    });
}
fn remaining_burst_ms(retired_ms: f64, now_ms: f64) -> u32 {
    let elapsed = now_ms - retired_ms;
    if elapsed.is_finite() && elapsed >= 0.0 {
        (super::COMMAND_ACTIVATION_DEDUP_MS - elapsed)
            .clamp(0.0, super::COMMAND_ACTIVATION_DEDUP_MS)
            .ceil() as u32
    } else {
        super::COMMAND_ACTIVATION_DEDUP_MS as u32
    }
}
/// (backdrop background, backdrop pointer-events, panel opacity) for an open or a
/// retired dialog. A retired dialog clears its backdrop and its panel together.
fn retired_style(inert: bool) -> (&'static str, &'static str, &'static str) {
    if inert {
        ("transparent", "none", "0")
    } else {
        ("#000a", "auto", "1")
    }
}
fn same_retirement(a: &RetiredDialog, b: &RetiredDialog) -> bool {
    std::sync::Arc::ptr_eq(&a.identity, &b.identity)
}

/// The command awaiting the operator's confirmation, if any.
pub(super) fn pending_command() -> Option<String> {
    PENDING
        .read()
        .as_ref()
        .map(|pending| pending.command.clone())
}

type Text = std::borrow::Cow<'static, str>;

/// Confirmations the backend serves with its layout (`ActionSpec::confirm`),
/// by command. The client stays generic: it only shows the backend's text.
static BACKEND: GlobalSignal<std::collections::HashMap<String, super::layout::ActionConfirm>> =
    Signal::global(std::collections::HashMap::new);

pub(in crate::telemetry_dashboard) fn set_backend_confirmations(
    actions: &[super::layout::ActionSpec],
) {
    let next: std::collections::HashMap<_, _> = actions
        .iter()
        .filter_map(|action| {
            action
                .confirm
                .clone()
                .map(|confirm| (action.cmd.clone(), confirm))
        })
        .collect();
    if *BACKEND.peek() != next {
        *BACKEND.write() = next;
    }
}

/// The dialog the action policy serves with this command's control now, if
/// any (`ActionControl::confirm`). The station refuses the plain press while
/// it is set, so it wins over every other dialog for the same command.
fn policy_confirmation(command: &str) -> Option<super::CommandConfirm> {
    super::ACTION_POLICY_SIGNAL
        .peek()
        .controls
        .iter()
        .find(|control| control.cmd == command)
        .and_then(|control| control.confirm.clone())
}

/// The one dialog a press of `command` shows, if any, with the station id to
/// send back: the action policy's, else the app's own copy, else the layout's.
fn dialog(command: &str) -> Option<((Text, Text, Text), Option<String>)> {
    if let Some(confirm) = policy_confirmation(command) {
        return Some((
            (
                confirm.title.into(),
                confirm.message.into(),
                confirm.button.into(),
            ),
            Some(confirm.id),
        ));
    }
    dialog_text(command).map(|text| (text, None))
}

/// (title, message, confirm button): the client's own copy, else the backend's.
fn dialog_text(command: &str) -> Option<(Text, Text, Text)> {
    if let Some((title, message, confirm)) = copy(command) {
        return Some((title.into(), message.into(), confirm.into()));
    }
    let backend = BACKEND.peek();
    let Some(confirm) = backend.get(command) else {
        return must_confirm(command).then(|| {
            (
                "Confirm valve command?".into(),
                "This control moves valves (the station did not send its own confirmation text). Send it now?".into(),
                "Send".into(),
            )
        });
    };
    Some((
        confirm.title.clone().into(),
        confirm.message.clone().into(),
        confirm.button.clone().into(),
    ))
}

/// Controls that always ask first, even when the layout that would carry the
/// station's confirmation is older than the policy that offers them (the
/// Actions tab adds missing sequence buttons from the policy alone).
fn must_confirm(command: &str) -> bool {
    matches!(command, "StartFillDumpTest" | "OpenDumpForTest")
}

/// (title, message, confirm button) for a command that asks first.
pub(in crate::telemetry_dashboard) fn copy(
    command: &str,
) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match command {
        "ResetFlightState" => (
            "Confirm reset",
            "Reset the shared flight state to Idle? This does not close valves or stop an active physical sequence. Confirm the system is safe first.",
            "Confirm reset",
        ),
        "ResetTClock" => (
            "Confirm reset",
            "Reset the displayed T-clock? Flight state and physical board sequences will not be changed.",
            "Confirm reset",
        ),
        super::igt::EXIT => (
            "Exit the ground test?",
            "The FC leaves ground-test mode (Off): no replay at the next Launch and pyro outputs back to normal flight behaviour. The FC refuses this while it is replaying a flight (SIM). The station stays in Integrated ground test mode.",
            "Exit ground test",
        ),
        _ => return None,
    })
}

pub(in crate::telemetry_dashboard) fn request(
    command: &str,
    owner: super::CommandOwner,
    dispatch: fn(&str, super::CommandOwner),
) {
    // Enter and LIVE PYRO go only through their own ticketed, confirmed
    // controls (POST /api/igt/prepare + confirm); never the plain command path.
    if super::igt::ticket_only(command) {
        return;
    }
    let Some(((title, message, confirm), confirmation)) = dialog(command) else {
        if owner.is_current() {
            dispatch(command, owner);
        }
        return;
    };
    if PENDING.peek().is_none() {
        *RETIRED.write() = None;
        *PENDING.write() = Some(PendingCommand {
            identity: std::sync::Arc::new(()),
            command: command.into(),
            message,
            title,
            confirm,
            dispatch,
            owner,
            station: super::UrlConfig::base_http(),
            session: crate::auth::current_token(),
            confirmation,
        });
    }
}

fn cancel_pending() {
    let cancelled = PENDING.write().take();
    if let Some(cancelled) = cancelled {
        retire_dialog(&cancelled);
        // The press opened a dialog; it never dispatched a command. Allow an
        // immediate, deliberate retry after Cancel or Escape instead of retaining
        // the activation debounce from that abandoned press.
        super::clear_command_feedback_latches();
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn CommandConfirmation() -> Element {
    use_drop(cancel_pending);
    let mut cancel_node = use_signal(|| None::<std::rc::Rc<MountedData>>);
    use_effect(move || {
        let pending = PENDING.read().clone();
        let mounted = cancel_node.read().clone();
        if let (Some(pending), Some(mounted)) = (pending, mounted) {
            spawn(async move {
                // Reused DOM does not fire onmounted again. Focus only the
                // current request's Cancel control after its pending render.
                let current = PENDING.peek().as_ref().is_some_and(|current| {
                    std::sync::Arc::ptr_eq(&current.identity, &pending.identity)
                });
                if current {
                    let _ = mounted.set_focus(true).await;
                }
            });
        }
    });
    // Reactive scope cancellation never grants dispatch. A remount retains the
    // inert geometry only for the original interval's remaining time. Each
    // cleanup is fenced by its exact identity so it cannot erase a new dialog.
    let _cleanup = use_resource(move || {
        let retired = RETIRED.read().clone();
        async move {
            if let Some(retired) = retired {
                let wait_ms = remaining_burst_ms(retired.retired_ms, super::monotonic_now_ms());
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(wait_ms).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_millis(u64::from(wait_ms))).await;
                let current = RETIRED
                    .peek()
                    .as_ref()
                    .is_some_and(|current| same_retirement(current, &retired));
                if current {
                    *RETIRED.write() = None;
                }
            }
        }
    });
    let pending = PENDING.read().clone();
    let retired = RETIRED.read().clone();
    let (message, title, confirm) = match (&pending, &retired) {
        (Some(pending), _) => (
            pending.message.clone(),
            pending.title.clone(),
            pending.confirm.clone(),
        ),
        (None, Some(retired)) => (
            retired.message.clone(),
            retired.title.clone(),
            retired.confirm.clone(),
        ),
        (None, None) => return rsx! {},
    };
    let inert = pending.is_none();
    let (backdrop, pointer_events, opacity) = retired_style(inert);
    rsx! {
        div {
            style: "position:fixed;inset:0;z-index:200000;background:{backdrop};pointer-events:{pointer_events};display:flex;align-items:center;justify-content:center;padding:20px;box-sizing:border-box;",
            onkeydown: move |event| { if event.key() == Key::Escape { cancel_pending(); } },
            div {
                class: "gs26-modal",
                "data-confirmation-retired": if inert { "true" } else { "false" },
                "aria-hidden": if inert { "true" },
                role: "alertdialog", "aria-modal": !inert, "aria-labelledby": "gs26-command-confirm-title", "aria-describedby": "gs26-command-confirm-message",
                style: "pointer-events:auto;opacity:{opacity};width:min(100%,480px);max-height:90vh;overflow:auto;background:var(--gs26-panel-background,#142534);color:var(--gs26-app-text,#e5e7eb);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:22px;box-sizing:border-box;box-shadow:0 12px 60px #0008;",
                h2 { id: "gs26-command-confirm-title", style: "margin:0 0 14px;font-size:20px;", "{title}" }
                p { id: "gs26-command-confirm-message", style: "line-height:1.5;", "{message}" }
                div { style: "display:flex;justify-content:flex-end;gap:12px;margin-top:22px;",
                    button {
                        disabled: inert,
                        autofocus: !inert,
                        // The autofocus attribute is not reapplied consistently when
                        // a webview mounts a second modal. Focus after every mount so
                        // Escape reaches this dialog rather than the underlying page.
                        onmounted: move |event| { cancel_node.set(Some(event.data())); },
                        style: "min-height:44px;padding:10px 18px;border-radius:8px;cursor:pointer;",
                        onclick: move |_| { cancel_pending(); }, "Cancel"
                    }
                    button {
                        class: "gs26-modal-danger",
                        disabled: inert,
                        style: "min-height:44px;padding:10px 18px;border-radius:8px;cursor:pointer;",
                        onclick: move |_| {
                            // Consume before dispatch: repeated clicks cannot submit twice.
                            // The existing dispatch rechecks permissions, connection and action policy.
                            let pending = PENDING.write().take();
                            if let Some(pending) = pending {
                                retire_dialog(&pending);
                                if pending.station == super::UrlConfig::base_http() && pending.session == crate::auth::current_token() && pending.owner.is_current() {
                                    let owner = match pending.confirmation {
                                        Some(id) => pending.owner.with_confirmation(id),
                                        None => pending.owner,
                                    };
                                    (pending.dispatch)(&pending.command, owner);
                                } else {
                                    *super::COMMAND_SEND_ERROR.write() = Some("Connection changed. Review the current station and confirm again.".into());
                                }
                            }
                        }, "{confirm}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod retired_dialog_tests {
    use super::*;

    #[test]
    fn burst_budget_never_renews_a_valid_original_retirement() {
        assert_eq!(remaining_burst_ms(100.0, 100.0), 450);
        assert_eq!(remaining_burst_ms(100.0, 549.0), 1);
        assert_eq!(remaining_burst_ms(100.0, 550.0), 0);
        assert_eq!(remaining_burst_ms(100.0, 900.0), 0);
    }

    #[test]
    fn a_retired_dialog_clears_its_panel_with_its_backdrop() {
        // Open: dark backdrop, drawn panel. Retired (burst shield): the backdrop and
        // the panel both stop being drawn at once; only the invisible hit area stays.
        assert_eq!(retired_style(false), ("#000a", "auto", "1"));
        assert_eq!(retired_style(true), ("transparent", "none", "0"));
    }

    #[test]
    fn invalid_ui_clock_is_bounded_without_command_authority() {
        assert_eq!(remaining_burst_ms(f64::NAN, 100.0), 450);
        assert_eq!(remaining_burst_ms(100.0, 99.0), 450);
    }

    #[test]
    fn igt_exit_asks_first_and_ticket_only_commands_never_dispatch_here() {
        let (title, message, confirm) = copy("IgtExit").expect("IgtExit is confirmed");
        assert!(title.contains("Exit the ground test") && confirm == "Exit ground test");
        assert!(message.contains("refuses this while it is replaying"));
        assert_eq!(copy("ResetTClock").unwrap().0, "Confirm reset");
        assert!(
            super::super::igt::ticket_only("IgtEnter")
                && super::super::igt::ticket_only("IgtThrust")
        );
    }

    #[test]
    fn a_backend_confirmation_asks_first_and_follows_the_layout() {
        fn app() -> Element {
            rsx! {}
        }
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || {
            assert!(dialog_text("BackendConfirmedCommand").is_none());
            let action: super::super::layout::ActionSpec = serde_json::from_value(serde_json::json!({
                "label": "x", "cmd": "BackendConfirmedCommand", "border": "#000", "bg": "#000", "fg": "#fff",
                "confirm": {"title": "Backend title", "message": "Backend message", "button": "Do it"}
            })).unwrap();
            set_backend_confirmations(std::slice::from_ref(&action));
            let (title, message, button) = dialog_text("BackendConfirmedCommand").expect("backend asks first");
            assert_eq!((title.as_ref(), message.as_ref(), button.as_ref()), ("Backend title", "Backend message", "Do it"));
            // The client's own copy keeps precedence; unconfirmed commands send directly.
            assert_eq!(dialog_text("ResetTClock").unwrap().0, "Confirm reset");
            assert!(dialog_text("OtherCommand").is_none());
            set_backend_confirmations(&[]);
            assert!(dialog_text("BackendConfirmedCommand").is_none());
            // The fill and dump test's valve presses ask first even without
            // the station's text; End (sends nothing) follows the layout.
            for cmd in ["StartFillDumpTest", "OpenDumpForTest"] {
                assert_eq!(dialog_text(cmd).expect(cmd).2, "Send");
            }
            assert!(dialog_text("EndFillDumpTest").is_none());
        });
    }

    #[test]
    fn the_policy_confirmation_is_the_one_dialog_and_carries_its_id() {
        fn app() -> Element {
            rsx! {}
        }
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || {
            let policy = |confirm: serde_json::Value| {
                *super::super::ACTION_POLICY_SIGNAL.write() = serde_json::from_value(serde_json::json!({
                    "key_enabled": true,
                    "controls": [
                        {"cmd": "SupplyOpen", "enabled": true, "blink": "none", "actuated": false, "confirm": confirm},
                        {"cmd": "ResetTClock", "enabled": true, "blink": "none", "actuated": null,
                         "confirm": {"id": "reset_id", "title": "Station reset title", "message": "m", "button": "b"}}
                    ]
                })).unwrap();
            };
            // The layout also asks for the same command: the policy's dialog wins.
            let action: super::super::layout::ActionSpec = serde_json::from_value(serde_json::json!({
                "label": "x", "cmd": "SupplyOpen", "border": "#000", "bg": "#000", "fg": "#fff",
                "confirm": {"title": "Layout title", "message": "Layout message", "button": "Layout"}
            })).unwrap();
            set_backend_confirmations(std::slice::from_ref(&action));
            policy(serde_json::json!({"id": "hold_open", "title": "Station title", "message": "Station message", "button": "Open anyway"}));
            let ((title, message, button), id) = dialog("SupplyOpen").expect("the policy asks first");
            assert_eq!(
                (title.as_ref(), message.as_ref(), button.as_ref(), id.as_deref()),
                ("Station title", "Station message", "Open anyway", Some("hold_open"))
            );
            // Over the app's own copy too: the station needs its id.
            let ((title, ..), id) = dialog("ResetTClock").unwrap();
            assert_eq!((title.as_ref(), id.as_deref()), ("Station reset title", Some("reset_id")));
            // Without the policy's dialog: the layout's, with nothing to send back.
            policy(serde_json::Value::Null);
            let ((title, ..), id) = dialog("SupplyOpen").expect("the layout asks");
            assert_eq!((title.as_ref(), id), ("Layout title", None));
            set_backend_confirmations(&[]);
            assert!(dialog("SupplyOpen").is_none());
            // A malformed confirmation reads as none; the policy still parses.
            policy(serde_json::json!({"title": "no id"}));
            assert!(dialog("SupplyOpen").is_none());
            policy(serde_json::json!({"id": "", "title": "t", "message": "m", "button": "b"}));
            assert!(dialog("SupplyOpen").is_none());
        });
    }

    #[test]
    fn retirement_identity_cannot_clear_an_equal_message_successor() {
        let first = RetiredDialog {
            identity: std::sync::Arc::new(()),
            message: "same".into(),
            title: "t".into(),
            confirm: "c".into(),
            retired_ms: 100.0,
        };
        let held = first.clone();
        let next = RetiredDialog {
            identity: std::sync::Arc::new(()),
            message: "same".into(),
            title: "t".into(),
            confirm: "c".into(),
            retired_ms: 100.0,
        };
        assert!(same_retirement(&first, &held));
        assert!(!same_retirement(&first, &next));
    }
}

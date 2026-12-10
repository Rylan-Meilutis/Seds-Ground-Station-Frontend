//! ABORT through the buttons' own press functions, down to the socket queue.
use super::*;
use crate::telemetry_dashboard as dashboard;
use dashboard::command_owner::{ClickOrigin, isolated_test_child, legacy_test_dom};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const SOURCE: &str = "header:abort:mobile";

fn connect() -> UnboundedReceiver<dashboard::QueuedCommand> {
    let (tx, rx) = unbounded_channel();
    *WS_SENDER.write() = Some(dashboard::WsSender { tx });
    rx
}
fn down() {
    dashboard::command_pointer_down(SOURCE, "Abort", 1, true, true, false);
}
fn click() {
    dashboard::command_click_with_origin(SOURCE, "Abort", ClickOrigin::Pointer, Some(1), false);
}
fn count(rx: &mut UnboundedReceiver<dashboard::QueuedCommand>) -> usize {
    std::iter::from_fn(|| rx.try_recv().ok())
        .inspect(|queued| assert_eq!(queued.owner.command(), "Abort"))
        .count()
}

#[tokio::test(flavor = "current_thread")]
async fn every_press_is_sent_however_long_or_soon() {
    if !isolated_test_child(module_path!(), "every_press_is_sent_however_long_or_soon") {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let mut rx = connect();
        for held_ms in [0., 600., 700., 2_000., 10_000.] {
            down();
            PENDING_COMMAND_PRESS
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .started_ms -= held_ms;
            click();
            assert_eq!(
                count(&mut rx),
                1,
                "held {held_ms} ms, straight after another"
            );
        }
        assert_eq!(notice(), None);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn a_reconnect_during_the_press_uses_the_new_connection() {
    if !isolated_test_child(
        module_path!(),
        "a_reconnect_during_the_press_uses_the_new_connection",
    ) {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let mut before = connect();
        down();
        *dashboard::WS_EPOCH.write() += 1;
        let mut after = connect();
        click();
        assert_eq!((count(&mut before), count(&mut after)), (0, 1));
    });
}

#[tokio::test(flavor = "current_thread")]
async fn a_press_that_is_not_sent_says_why() {
    if !isolated_test_child(module_path!(), "a_press_that_is_not_sent_says_why") {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let connected = |on| {
            dashboard::FRONTEND_NETWORK_METRICS_STATE
                .lock()
                .unwrap()
                .ws_connected = on;
        };
        let press = |expected: &str| {
            let before = marker("Abort");
            down();
            click();
            assert_eq!(notice().as_deref(), Some(expected));
            assert_ne!(
                marker("Abort"),
                before,
                "the shell may try again on release"
            );
        };
        press("ABORT not sent: no connection to the station");
        let mut rx = connect();
        connected(false);
        press("ABORT not sent: no connection to the station");
        connected(true);

        let policy = ACTION_POLICY_SIGNAL.read().clone();
        ACTION_POLICY_SIGNAL.write().controls.push(
            serde_json::from_value(serde_json::json!({"cmd":"Abort","enabled":false,
                "blink":"none","actuated":null,"disabled_reason":"Not in this mode."}))
            .unwrap(),
        );
        press("ABORT not sent: Not in this mode");
        *ACTION_POLICY_SIGNAL.write() = policy;
        assert_eq!(count(&mut rx), 0);

        // Sent again: the old text goes at once.
        down();
        click();
        assert_eq!((count(&mut rx), notice()), (1, None));

        // The connection ends with the ABORT still queued, and stays closed.
        down();
        click();
        assert_eq!(notice(), None);
        lost_with_queue(&mut rx);
        assert_eq!(
            notice().as_deref(),
            Some("ABORT not sent: the connection to the station changed")
        );
        down();
        click();
        assert!(
            notice()
                .unwrap()
                .starts_with("ABORT not sent: no connection to the station")
        );
        let _rx = connect();
        connected(true);

        // Lost later, in the native connection.
        let owner = CommandOwner::capture("Abort").unwrap();
        let before = marker("Abort");
        lost_in_connection(&owner, true);
        assert!(notice().unwrap().starts_with("ABORT not confirmed"));
        assert_eq!(
            marker("Abort"),
            before,
            "it may have arrived: no second try"
        );
        lost_in_connection(&owner, false);
        assert!(notice().unwrap().starts_with("ABORT not sent"));

        auth::set_current_session(auth::StoredAuthSession {
            token: "viewer".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                ..Default::default()
            },
        });
        press("ABORT not sent: your account may not send it");
        assert!(!on_page() && marker("StartFill").is_none());
        assert_eq!(count(&mut rx), 0);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn rrls_without_the_primary_keeps_abort_and_says_why() {
    if !isolated_test_child(
        module_path!(),
        "rrls_without_the_primary_keeps_abort_and_says_why",
    ) {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        auth::set_current_session(auth::StoredAuthSession {
            token: "operator".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                station_role: Some("rrls".into()),
                permissions: auth::Permissions {
                    view_data: true,
                    send_commands: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        });
        assert!(!auth::can_send_command("Abort") && on_page());
        click();
        assert_eq!(
            notice().as_deref(),
            Some("ABORT not sent: Primary GS link not ready")
        );
    });
}

#[tokio::test(flavor = "current_thread")]
async fn only_a_new_abort_of_the_station_ends_the_text() {
    if !isolated_test_child(
        module_path!(),
        "only_a_new_abort_of_the_station_ends_the_text",
    ) {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let report = |epoch: Option<u64>| {
            watch_progress(&dashboard::BoardAbortSnapshot {
                abort_progress: epoch.map(|epoch| dashboard::AbortProgress {
                    epoch,
                    ..Default::default()
                }),
                ..Default::default()
            });
            notice().is_some()
        };
        not_sent("no connection to the station");
        assert!(report(Some(4)), "the first report: an Abort of before");
        assert!(report(Some(4)), "the same Abort again");
        assert!(report(None), "a reset");
        assert!(!report(Some(5)), "a new Abort");
    });
}

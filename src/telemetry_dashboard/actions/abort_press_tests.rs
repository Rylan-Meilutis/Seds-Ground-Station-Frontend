//! ABORT through the buttons' own press functions, down to the socket queue.
use super::*;
use crate::telemetry_dashboard as dashboard;
use dashboard::ACTION_POLICY_SIGNAL;
use dashboard::command_owner::{ClickOrigin, isolated_test_child, legacy_test_dom};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const SOURCE: &str = "header:abort:mobile";
const SENDING: &str = "ABORT sending over HTTP (no live link)";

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
        // No socket: the press goes once over HTTP (its outcome in
        // `socket_down_sends_one_post_per_press`).
        let over_http = || {
            down();
            click();
            assert_eq!(notice().as_deref(), Some(SENDING));
        };
        over_http();
        let mut rx = connect();
        connected(false);
        over_http();
        connected(true);

        assert_eq!(count(&mut rx), 0);

        // The station's Abort control switched off: a manual ABORT is still
        // sent (the station decides again), and says nothing.
        let policy = ACTION_POLICY_SIGNAL.read().clone();
        ACTION_POLICY_SIGNAL.write().controls.push(
            serde_json::from_value(serde_json::json!({"cmd":"Abort","enabled":false,
                "blink":"none","actuated":null,"disabled_reason":"Not in this mode."}))
            .unwrap(),
        );
        down();
        click();
        assert_eq!((count(&mut rx), notice()), (1, None));
        *ACTION_POLICY_SIGNAL.write() = policy;

        // All software controls off: ABORT alone is still sent.
        ACTION_POLICY_SIGNAL.write().software_buttons_enabled = false;
        down();
        click();
        dashboard::command_pointer_down("action:Dump", "Dump", 2, true, true, false);
        dashboard::command_click_with_origin(
            "action:Dump",
            "Dump",
            ClickOrigin::Pointer,
            Some(2),
            false,
        );
        assert_eq!(count(&mut rx), 1);
        ACTION_POLICY_SIGNAL.write().software_buttons_enabled = true;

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
        over_http();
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
        assert!(marker("StartFill").is_none());
        assert_eq!(count(&mut rx), 0);
    });
}

/// Answers one POST /api/command, then sends back what it received.
fn station(reply: &str) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let reply = reply.to_owned();
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (mut request, mut buffer) = (String::new(), [0; 2048]);
        while !request.ends_with("\"Abort\"") {
            let read = stream.read(&mut buffer).unwrap();
            assert_ne!(read, 0, "{request}");
            request.push_str(std::str::from_utf8(&buffer[..read]).unwrap());
        }
        let (status, body) = reply.split_once('|').unwrap();
        write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        request
    });
    (base, thread)
}
fn rrls(proxy: Option<auth::CommandProxyStatus>, send_commands: bool) {
    auth::set_current_session(auth::StoredAuthSession {
        token: "operator".into(),
        remember_me: false,
        session: auth::SessionStatus {
            authenticated: true,
            station_role: Some("rrls".into()),
            command_proxy: proxy,
            permissions: auth::Permissions {
                view_data: true,
                send_commands,
                ..Default::default()
            },
            ..Default::default()
        },
    });
    // What an RRLS serves without a main station to mirror.
    *ACTION_POLICY_SIGNAL.write() = serde_json::from_value(serde_json::json!({
        "key_enabled":false,"software_buttons_enabled":false,"controls":[]}))
    .unwrap();
}
fn linked() -> auth::CommandProxyStatus {
    auth::CommandProxyStatus {
        supported: true,
        paired: true,
        connected: true,
        available: true,
        supported_commands: vec!["Abort".into()],
        ..Default::default()
    }
}
async fn shown(dom: &mut VirtualDom) -> String {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if let Some(text) = dom.in_scope(ScopeId::ROOT, notice) {
                return text;
            }
            let wait = std::time::Duration::from_millis(5);
            let _ = tokio::time::timeout(wait, dom.wait_for_work()).await;
            dom.render_immediate_to_vec();
        }
    })
    .await
    .expect("the button says what became of it")
}

#[tokio::test(flavor = "current_thread")]
async fn rrls_sends_abort_without_the_main_station() {
    if !isolated_test_child(module_path!(), "rrls_sends_abort_without_the_main_station") {
        return;
    }
    let retained = r#"202 Accepted|{"supported":true,"primary_mode":null,"pending":null,"reason":"","last":{"request_id":"a1","operation":"Abort","phase":"local_stop_retained","error":"Primary observation and actual board readback are pending."}}"#;
    let refused = "403 Forbidden|Command permission was revoked.";
    for (before, at_release, reply, expected) in [
        (None, None, retained, NO_MAIN_STATION),
        // Not paired.
        (
            Some(auth::CommandProxyStatus::default()),
            Some(auth::CommandProxyStatus::default()),
            retained,
            NO_MAIN_STATION,
        ),
        // Link lost during the press.
        (
            Some(linked()),
            Some(auth::CommandProxyStatus {
                available: false,
                connected: false,
                ..linked()
            }),
            retained,
            NO_MAIN_STATION,
        ),
        (
            None,
            None,
            refused,
            "ABORT not sent: HTTP 403: Command permission was revoked",
        ),
    ] {
        let (base, server) = station(reply);
        let mut dom = legacy_test_dom(&base);
        dom.in_scope(ScopeId::ROOT, || {
            rrls(before, true);
            down();
            auth::update_command_proxy(at_release);
            assert_eq!(abort_sendable(), Ok(()));
            click();
        });
        assert_eq!(shown(&mut dom).await, expected);
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/command "), "{request}");
    }
    // No answer at all: it is never called sent.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let mut dom = legacy_test_dom(&base);
    dom.in_scope(ScopeId::ROOT, || {
        rrls(None, true);
        click();
    });
    let text = shown(&mut dom).await;
    assert!(text.starts_with("ABORT not confirmed: "), "{text}");
    // A viewer is refused here, with the reason.
    dom.in_scope(ScopeId::ROOT, || {
        rrls(None, false);
        assert!(abort_sendable().is_err());
        click();
        assert_eq!(
            notice().as_deref(),
            Some("ABORT not sent: your account may not send it")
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

#[test]
fn rrls_outcomes_of_a_forwarded_abort() {
    let request = |operation: &str, phase: &str, error: Option<&str>| auth::CommandProxyRequest {
        request_id: "a1".into(),
        operation: operation.into(),
        phase: phase.into(),
        primary_accepted: phase == "accepted_by_primary",
        device_confirmed: false,
        error: error.map(Into::into),
    };
    let outcome = |pending, last| {
        rrls_outcome(&auth::CommandProxyStatus {
            pending,
            last,
            ..linked()
        })
    };
    let last = |phase, error| outcome(None, Some(request("Abort", phase, error)));
    let again = "ABORT not confirmed by the main station. Press again.";
    assert_eq!(outcome(None, None), None);
    assert_eq!(last("accepted_by_primary", None), None);
    for error in [
        None,
        Some(again),
        Some("Primary response was not confirmed."),
    ] {
        assert_eq!(last("unknown", error).as_deref(), Some(again));
    }
    assert_eq!(
        last("local_stop_retained", Some(again)).as_deref(),
        Some(NO_MAIN_STATION)
    );
    assert_eq!(
        last("rejected_by_primary", Some("Denied")).unwrap(),
        "ABORT refused by the main station: Denied"
    );
    assert_eq!(
        last("denied", Some("Session expired.")).unwrap(),
        "ABORT not confirmed by the main station: Session expired."
    );
    // A new press on the way wins over the last outcome until it is late too.
    let old = || Some(request("Abort", "unknown", Some(again)));
    let waiting = |error| Some(request("Abort", "pending_primary", error));
    assert_eq!(outcome(waiting(None), old()), None);
    assert_eq!(outcome(waiting(Some(again)), old()).as_deref(), Some(again));
    // Another command's outcome is not ABORT's.
    assert_eq!(outcome(None, Some(request("Dump", "unknown", None))), None);
}

/// Rylan (2026-12-29): ABORT is never greyed out or disabled. Without a
/// socket the HTTP route is only an informational line beside the red button
/// (`unsent_reason`); the station's Abort control never holds a press back
/// (`abort_sendable`). An account that
/// may never send it is not asked here: the button is hidden for it (2026-12-28
/// rule), so `unsent_reason` says nothing then.
#[tokio::test(flavor = "current_thread")]
async fn the_reason_a_press_would_not_go_out_is_only_a_line() {
    if !isolated_test_child(
        module_path!(),
        "the_reason_a_press_would_not_go_out_is_only_a_line",
    ) {
        return;
    }
    legacy_test_dom("http://station.invalid").in_scope(ScopeId::ROOT, || {
        let now = unsent_reason;
        let socket = |connected: bool| {
            dashboard::FRONTEND_NETWORK_METRICS_STATE
                .lock()
                .unwrap()
                .ws_connected = connected;
        };
        // The HTTP line follows what a press would do (`send`), not the
        // connection signal alone.
        *WS_SENDER.write() = None;
        socket(true);
        *dashboard::WS_CONNECTED_SIGNAL.write() = true;
        assert_eq!(
            now().as_deref(),
            Some(HTTP_ONLY_LINE),
            "no sender: a press goes over HTTP"
        );
        assert_eq!(abort_sendable(), Ok(()));
        let _rx = connect();
        socket(false);
        assert_eq!(
            now().as_deref(),
            Some(HTTP_ONLY_LINE),
            "socket not connected: a press goes over HTTP"
        );
        socket(true);
        *dashboard::WS_CONNECTED_SIGNAL.write() = false;
        assert_eq!(now(), None, "a press is sent: no line");
        ACTION_POLICY_SIGNAL.write().software_buttons_enabled = false;
        assert_eq!(now(), None, "ABORT is sent with software controls off too");
        // The station's Abort control switched off: a press still goes out,
        // so no line and nothing in the way.
        ACTION_POLICY_SIGNAL.write().controls.push(
            serde_json::from_value(serde_json::json!({"cmd":"Abort","enabled":false,
                "blink":"none","actuated":null,"disabled_reason":"Not in this mode."}))
            .unwrap(),
        );
        assert_eq!(
            now(),
            None,
            "the station's Abort control holds nothing back"
        );
        assert_eq!(abort_sendable(), Ok(()));
        ACTION_POLICY_SIGNAL
            .write()
            .controls
            .retain(|control| control.cmd != COMMAND);
        // A viewer never sees the button: no line either.
        auth::set_current_session(auth::StoredAuthSession {
            token: "viewer".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                ..Default::default()
            },
        });
        assert_eq!(now(), None);
    });
}

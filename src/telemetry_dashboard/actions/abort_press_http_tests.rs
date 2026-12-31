//! ABORT without a socket: one `POST /api/command` per press, never more
//! (Rylan, 2026-12-30), through the buttons' own press functions.
use super::*;
use crate::telemetry_dashboard as dashboard;
use dashboard::command_owner::{
    ClickOrigin, CommandReply, PostFailure, isolated_test_child, legacy_test_dom,
};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const SOURCE: &str = "header:abort:mobile";
const SENDING: &str = "ABORT sending over HTTP (no live link)";
const ACCEPTED: &str = "202 Accepted|manual Abort intent retained; board readback required";

/// A station that answers every `POST /api/command` with `reply`
/// ("status|body") and keeps each one; other requests get 404.
struct Station {
    base: String,
    posts: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}
/// The answer to the n-th POST: after `delay_ms`, "status|body". The last
/// one answers every later POST.
type Answers = Vec<(u64, &'static str)>;
impl Station {
    fn start(reply: &'static str) -> Self {
        Self::answering(vec![(0, reply)])
    }
    /// Each connection on its own thread: answers may come out of order.
    fn answering(answers: Answers) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (posts, stop) = (Arc::default(), Arc::<AtomicBool>::default());
        let (kept, stopped) = (Arc::clone(&posts), Arc::clone(&stop));
        let answers = Arc::new(answers);
        std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (kept, answers) = (Arc::clone(&kept), Arc::clone(&answers));
                        std::thread::spawn(move || serve(stream, &answers, &kept));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self { base, posts, stop }
    }
    fn posts(&self) -> Vec<String> {
        self.posts.lock().unwrap().clone()
    }
}
impl Drop for Station {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(mut stream: std::net::TcpStream, answers: &Answers, posts: &Mutex<Vec<String>>) {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let (mut request, mut buffer) = (Vec::new(), [0; 2048]);
    let head_end = loop {
        if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => request.extend_from_slice(&buffer[..read]),
        }
    };
    let head = String::from_utf8_lossy(&request[..head_end]).to_string();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while request.len() < head_end + length {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => request.extend_from_slice(&buffer[..read]),
        }
    }
    let text = String::from_utf8_lossy(&request).to_string();
    let (status, body) = if text.starts_with("POST /api/command ") {
        let (delay, reply) = {
            let mut posts = posts.lock().unwrap();
            posts.push(text);
            answers[(posts.len() - 1).min(answers.len() - 1)]
        };
        std::thread::sleep(Duration::from_millis(delay));
        reply.split_once('|').unwrap()
    } else {
        ("404 Not Found", "")
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn press(dom: &VirtualDom) {
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::command_pointer_down(SOURCE, "Abort", 1, true, true, false);
        dashboard::command_click_with_origin(SOURCE, "Abort", ClickOrigin::Pointer, Some(1), false);
    });
}
fn no_socket(dom: &VirtualDom) {
    dom.in_scope(ScopeId::ROOT, || *WS_SENDER.write() = None);
}
fn connect(dom: &VirtualDom) -> UnboundedReceiver<dashboard::QueuedCommand> {
    let (tx, rx) = unbounded_channel();
    dom.in_scope(ScopeId::ROOT, || {
        *WS_SENDER.write() = Some(dashboard::WsSender { tx });
    });
    rx
}
async fn pump(dom: &mut VirtualDom, for_ms: u64) {
    let until = tokio::time::Instant::now() + Duration::from_millis(for_ms);
    while tokio::time::Instant::now() < until {
        let _ = tokio::time::timeout(Duration::from_millis(5), dom.wait_for_work()).await;
        dom.render_immediate_to_vec();
    }
}
/// The text the button settles on after the HTTP try.
async fn outcome(dom: &mut VirtualDom) -> String {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            match dom.in_scope(ScopeId::ROOT, notice) {
                Some(text) if text != SENDING => return text,
                _ => pump(dom, 5).await,
            }
        }
    })
    .await
    .expect("the button says what became of the HTTP try")
}

#[tokio::test(flavor = "current_thread")]
async fn socket_down_sends_one_post_per_press() {
    if !isolated_test_child(module_path!(), "socket_down_sends_one_post_per_press") {
        return;
    }
    let station = Station::start(ACCEPTED);
    let mut dom = legacy_test_dom(&station.base);
    no_socket(&dom);
    press(&dom);
    assert_eq!(
        dom.in_scope(ScopeId::ROOT, notice).as_deref(),
        Some(SENDING)
    );
    assert_eq!(
        outcome(&mut dom).await,
        "ABORT sent over HTTP, station accepted (HTTP 202): manual Abort intent retained; board readback required"
    );
    let posts = station.posts();
    assert_eq!(posts.len(), 1, "one POST for one press");
    assert!(posts[0].ends_with("\r\n\r\n\"Abort\""), "{}", posts[0]);
    assert!(
        posts[0]
            .to_ascii_lowercase()
            .contains("authorization: bearer owned-test-token"),
        "the socket's session: {}",
        posts[0]
    );
    // No repeats over time: nothing more without a new press.
    pump(&mut dom, 2_500).await;
    assert_eq!(station.posts().len(), 1, "no resend over time");
    // A new press is a new one-shot.
    press(&dom);
    outcome(&mut dom).await;
    pump(&mut dom, 1_000).await;
    assert_eq!(station.posts().len(), 2, "a second press, a second POST");
}

/// The native socket is still connecting: its queue would take the press and
/// drop it if that fails. The press goes over HTTP only, never also there.
#[tokio::test(flavor = "current_thread")]
async fn a_connecting_socket_gets_nothing_and_http_one() {
    if !isolated_test_child(
        module_path!(),
        "a_connecting_socket_gets_nothing_and_http_one",
    ) {
        return;
    }
    let station = Station::start(ACCEPTED);
    let mut dom = legacy_test_dom(&station.base);
    let mut rx = connect(&dom);
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::FRONTEND_NETWORK_METRICS_STATE
            .lock()
            .unwrap()
            .ws_connected = false;
        assert_eq!(unsent_reason().as_deref(), Some(HTTP_ONLY_LINE));
    });
    press(&dom);
    assert!(outcome(&mut dom).await.starts_with("ABORT sent over HTTP"));
    pump(&mut dom, 500).await;
    assert!(rx.try_recv().is_err(), "nothing on the socket");
    assert_eq!(station.posts().len(), 1);
    // The socket closed with a sender left: the sender refuses, HTTP once.
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::FRONTEND_NETWORK_METRICS_STATE
            .lock()
            .unwrap()
            .ws_connected = true;
    });
    rx.close();
    press(&dom);
    assert!(outcome(&mut dom).await.starts_with("ABORT sent over HTTP"));
    pump(&mut dom, 500).await;
    assert_eq!(station.posts().len(), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn socket_up_sends_no_post() {
    if !isolated_test_child(module_path!(), "socket_up_sends_no_post") {
        return;
    }
    let station = Station::start(ACCEPTED);
    let mut dom = legacy_test_dom(&station.base);
    let mut rx = connect(&dom);
    press(&dom);
    assert_eq!(dom.in_scope(ScopeId::ROOT, notice), None);
    assert_eq!(rx.try_recv().unwrap().owner.command(), "Abort");
    assert!(rx.try_recv().is_err(), "one on the socket");
    pump(&mut dom, 1_500).await;
    assert_eq!(
        station.posts(),
        Vec::<String>::new(),
        "no POST with the socket up"
    );
    dom.in_scope(ScopeId::ROOT, || assert_eq!(unsent_reason(), None));
}

#[tokio::test(flavor = "current_thread")]
async fn a_refusal_shows_as_refused() {
    if !isolated_test_child(module_path!(), "a_refusal_shows_as_refused") {
        return;
    }
    let station = Station::start("403 Forbidden|permission denied");
    let mut dom = legacy_test_dom(&station.base);
    no_socket(&dom);
    let before = dom.in_scope(ScopeId::ROOT, || marker("Abort"));
    press(&dom);
    assert_eq!(
        outcome(&mut dom).await,
        "ABORT refused over HTTP (HTTP 403): permission denied"
    );
    assert_ne!(dom.in_scope(ScopeId::ROOT, || marker("Abort")), before);
    pump(&mut dom, 1_500).await;
    assert_eq!(station.posts().len(), 1, "a refusal is not tried again");
}

#[tokio::test(flavor = "current_thread")]
async fn http_down_too_is_not_sent() {
    if !isolated_test_child(module_path!(), "http_down_too_is_not_sent") {
        return;
    }
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let mut dom = legacy_test_dom(&base);
    no_socket(&dom);
    press(&dom);
    let text = outcome(&mut dom).await;
    assert!(
        text.starts_with("ABORT not sent: no connection to the station, also not over HTTP ("),
        "{text}"
    );
}

/// A late HTTP answer never replaces what a newer press shows, nor touches
/// its feedback: not after a press on the restored socket, and not when two
/// HTTP answers come back out of order.
#[tokio::test(flavor = "current_thread")]
async fn a_late_answer_never_replaces_a_newer_press() {
    if !isolated_test_child(module_path!(), "a_late_answer_never_replaces_a_newer_press") {
        return;
    }
    let refused_late = (1_500, "403 Forbidden|permission denied");
    let station = Station::answering(vec![refused_late, (0, ACCEPTED), refused_late]);
    let mut dom = legacy_test_dom(&station.base);
    no_socket(&dom);
    let marker_now = |dom: &VirtualDom| dom.in_scope(ScopeId::ROOT, || marker("Abort"));
    let before = marker_now(&dom);
    // Out of order: press 1's refusal comes after press 2's acceptance.
    press(&dom);
    pump(&mut dom, 200).await;
    press(&dom);
    let accepted = outcome(&mut dom).await;
    assert!(accepted.starts_with("ABORT sent over HTTP"), "{accepted}");
    pump(&mut dom, 2_000).await;
    assert_eq!(station.posts().len(), 2);
    assert_eq!(
        dom.in_scope(ScopeId::ROOT, notice),
        Some(accepted),
        "press 2 stays"
    );
    assert_eq!(
        marker_now(&dom),
        before,
        "press 1's refusal counted nothing"
    );
    // In flight, then the socket is back and takes a new press.
    press(&dom);
    pump(&mut dom, 200).await;
    let mut rx = connect(&dom);
    press(&dom);
    assert_eq!(rx.try_recv().unwrap().owner.command(), "Abort");
    assert_eq!(
        dom.in_scope(ScopeId::ROOT, notice),
        None,
        "the socket press is sent"
    );
    pump(&mut dom, 2_000).await;
    assert_eq!(station.posts().len(), 3, "the socket press sent no POST");
    assert_eq!(
        dom.in_scope(ScopeId::ROOT, notice),
        None,
        "the late refusal shows nothing"
    );
    assert_eq!(marker_now(&dom), before);
}

/// The app does not know yet that the station is an RRLS: its proxy status
/// reply is shown as for a forwarded ABORT, never as "accepted".
#[tokio::test(flavor = "current_thread")]
async fn an_rrls_reply_is_read_as_one() {
    if !isolated_test_child(module_path!(), "an_rrls_reply_is_read_as_one") {
        return;
    }
    let station = Station::start(
        r#"202 Accepted|{"supported":true,"primary_mode":null,"pending":null,"reason":"","last":{"request_id":"a1","operation":"Abort","phase":"local_stop_retained","error":"Primary observation and actual board readback are pending."}}"#,
    );
    let mut dom = legacy_test_dom(&station.base);
    no_socket(&dom);
    press(&dom);
    assert_eq!(outcome(&mut dom).await, NO_MAIN_STATION);
}

#[test]
fn what_each_http_answer_shows() {
    use HttpOutcome::{Accepted, Show};
    let reply = |status, text: &str| {
        Ok(CommandReply {
            status,
            text: text.into(),
            local: false,
        })
    };
    // Never that a board has it.
    let Accepted(text) = http_outcome(reply(202, "[1]")) else {
        panic!("accepted")
    };
    assert_eq!(text, "ABORT sent over HTTP, station accepted (HTTP 202)");
    assert!(!text.to_lowercase().contains("board"));
    assert!(matches!(
        http_outcome(reply(202, r#"{"supported":true}"#)),
        HttpOutcome::Proxy(_)
    ));
    for status in [408, 429, 500, 503] {
        let Show(text, not_sent) = http_outcome(reply(status, "busy")) else {
            panic!("{status}")
        };
        assert!(text.starts_with("ABORT not confirmed"), "{text}");
        assert!(!not_sent, "it may have acted: never \"not sent\"");
    }
    assert_eq!(
        http_outcome(reply(401, "")),
        Show(
            "ABORT refused over HTTP (HTTP 401): no reason given".into(),
            true
        )
    );
    // A local station answers inside the app: never "refused over HTTP".
    assert_eq!(
        http_outcome(Ok(CommandReply {
            status: 409,
            text: "Demo: “Abort” acknowledged. Nothing was sent; no station is connected.".into(),
            local: true,
        })),
        Show(
            "ABORT not sent: Demo: “Abort” acknowledged. Nothing was sent; no station is connected"
                .into(),
            true
        )
    );
    assert_eq!(
        http_outcome(Err(PostFailure::Unknown("reset".into()))),
        Show(
            "ABORT not confirmed: no answer over HTTP (reset). Press again".into(),
            false
        )
    );
    assert_eq!(
        http_outcome(Err(PostFailure::TimedOut)),
        Show(
            "ABORT not confirmed: no answer over HTTP within 15 s. Press again".into(),
            false
        )
    );
    // Retired: not "no connection".
    assert_eq!(
        http_outcome(Err(PostFailure::NotSent(
            "Command retired: original station, login or connection changed.".into()
        ))),
        Show(
            "ABORT not sent: Command retired: original station, login or connection changed".into(),
            true
        )
    );
    let Show(text, false) = http_outcome(Err(PostFailure::Retired("x".into()))) else {
        panic!("retired while out: may have arrived")
    };
    assert!(
        text.contains("changed while it was out over HTTP"),
        "{text}"
    );
    let Show(text, true) = http_outcome(Err(PostFailure::NoConnection("refused".into()))) else {
        panic!("no connection")
    };
    assert!(text.starts_with("ABORT not sent: no connection to the station"));
}
